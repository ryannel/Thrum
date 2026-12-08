"""Deterministic Blender 5.2.3 LTS mesh, skinning, math, and texture utilities for FOREST-ASSETS WP3."""
import math
import struct
import zlib

import bpy
import bmesh
from mathutils import Vector, Quaternion, Matrix
import numpy as np


IDENT_Q = (0.0, 0.0, 0.0, 1.0)
ONE_S = (1.0, 1.0, 1.0)


def q_mul(a, b):
    """Multiply two XYZW quaternions."""
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


def q_norm(q):
    n = math.sqrt(sum(c * c for c in q))
    if n < 1e-12:
        return IDENT_Q
    return tuple(c / n for c in q)


def q_slerp(a, b, t):
    """Spherical linear interpolation between two XYZW unit quaternions."""
    a, b = q_norm(a), q_norm(b)
    dot = sum(x * y for x, y in zip(a, b))
    if dot < 0.0:
        b = tuple(-x for x in b)
        dot = -dot
    if dot > 0.9995:
        return q_norm(tuple(x + t * (y - x) for x, y in zip(a, b)))
    th0 = math.acos(min(1.0, dot))
    th = th0 * t
    s0 = math.cos(th) - dot * math.sin(th) / math.sin(th0)
    s1 = math.sin(th) / math.sin(th0)
    return tuple(s0 * x + s1 * y for x, y in zip(a, b))


def q_axis(axis, angle):
    """Unit XYZW quaternion for rotation around axis ('x', 'y', 'z') by angle radians."""
    h = 0.5 * angle
    s, c = math.sin(h), math.cos(h)
    if axis == "x":
        return (s, 0.0, 0.0, c)
    if axis == "y":
        return (0.0, s, 0.0, c)
    if axis == "z":
        return (0.0, 0.0, s, c)
    raise ValueError(axis)


def q_euler_zxy(rz=0.0, rx=0.0, ry=0.0):
    """Compose Z (pitch in +X-forward Y-up), then X (roll), then Y (yaw)."""
    return q_norm(q_mul(q_mul(q_axis("y", ry), q_axis("z", rz)), q_axis("x", rx)))


def q_rot_vec(q, v):
    qx, qy, qz, qw = q
    vx, vy, vz = v
    tx = 2.0 * (qy * vz - qz * vy)
    ty = 2.0 * (qz * vx - qx * vz)
    tz = 2.0 * (qx * vy - qy * vx)
    return (
        vx + qw * tx + (qy * tz - qz * ty),
        vy + qw * ty + (qz * tx - qx * tz),
        vz + qw * tz + (qx * ty - qy * tx),
    )


def smoothstep(u):
    u = max(0.0, min(1.0, u))
    return u * u * (3.0 - 2.0 * u)


def smootherstep(u):
    u = max(0.0, min(1.0, u))
    return u * u * u * (u * (6.0 * u - 15.0) + 10.0)


def lerp(a, b, t):
    return a + (b - a) * t


def fk_world_positions(joints, pose):
    """Evaluate world-space (pos, rot) for each joint in a parent-first hierarchy."""
    world = []
    for idx, j in enumerate(joints):
        tr, rot, _ = pose[idx]
        p = j["parent"]
        if p is None:
            world.append((tuple(tr), q_norm(rot)))
        else:
            p_pos, p_rot = world[p]
            r_tr = q_rot_vec(p_rot, tr)
            w_pos = (p_pos[0] + r_tr[0], p_pos[1] + r_tr[1], p_pos[2] + r_tr[2])
            w_rot = q_norm(q_mul(p_rot, rot))
            world.append((w_pos, w_rot))
    return world


def write_png_rgba(path, rgba_u8):
    """Write an HxWx4 uint8 array as a deterministic PNG."""
    h, w, c = rgba_u8.shape
    assert c == 4 and rgba_u8.dtype == np.uint8
    raw = b"".join(b"\x00" + rgba_u8[y].tobytes() for y in range(h))
    compressed = zlib.compress(raw, level=6)

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", compressed) + chunk(b"IEND", b"")
    path.write_bytes(png)


def reset_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def add_loft_to_bm(bm, rings, uv_layer, u_range, v_range, cap_start=True, cap_end=True, flip=False):
    """Add a closed-ring lofted organic surface to bmesh.

    rings: list of rings, each ring is a list of (x, y, z) tuples of equal length N.
    u_range: (u0, u1) mapped around circumference; v_range: (v0, v1) along rings.
    """
    n_rings = len(rings)
    n_sides = len(rings[0])
    vert_rings = []
    for r in rings:
        assert len(r) == n_sides
        vert_rings.append([bm.verts.new(Vector(p)) for p in r])

    u0, u1 = u_range
    v0, v1 = v_range
    for k in range(n_rings - 1):
        vk0 = lerp(v0, v1, k / max(1, n_rings - 1))
        vk1 = lerp(v0, v1, (k + 1) / max(1, n_rings - 1))
        for j in range(n_sides):
            jn = (j + 1) % n_sides
            uj0 = lerp(u0, u1, j / n_sides)
            uj1 = lerp(u0, u1, (j + 1) / n_sides)
            v_a = vert_rings[k][j]
            v_b = vert_rings[k][jn]
            v_c = vert_rings[k + 1][jn]
            v_d = vert_rings[k + 1][j]
            quad = (v_a, v_d, v_c, v_b) if flip else (v_a, v_b, v_c, v_d)
            uvs = ((uj0, vk0), (uj0, vk1), (uj1, vk1), (uj1, vk0)) if flip else ((uj0, vk0), (uj1, vk0), (uj1, vk1), (uj0, vk1))
            try:
                f = bm.faces.new(quad)
                f.smooth = True
                for loop, uv in zip(f.loops, uvs):
                    loop[uv_layer].uv = uv
            except ValueError:
                pass

    if cap_start:
        center = sum((Vector(p) for p in rings[0]), Vector((0, 0, 0))) / n_sides
        vc = bm.verts.new(center)
        um = 0.5 * (u0 + u1)
        for j in range(n_sides):
            jn = (j + 1) % n_sides
            tri = (vc, vert_rings[0][j], vert_rings[0][jn]) if flip else (vc, vert_rings[0][jn], vert_rings[0][j])
            try:
                f = bm.faces.new(tri)
                f.smooth = True
                for loop in f.loops:
                    loop[uv_layer].uv = (um, v0)
            except ValueError:
                pass

    if cap_end:
        center = sum((Vector(p) for p in rings[-1]), Vector((0, 0, 0))) / n_sides
        vc = bm.verts.new(center)
        um = 0.5 * (u0 + u1)
        for j in range(n_sides):
            jn = (j + 1) % n_sides
            tri = (vc, vert_rings[-1][jn], vert_rings[-1][j]) if flip else (vc, vert_rings[-1][j], vert_rings[-1][jn])
            try:
                f = bm.faces.new(tri)
                f.smooth = True
                for loop in f.loops:
                    loop[uv_layer].uv = (um, v1)
            except ValueError:
                pass


def add_ellipsoid_to_bm(bm, center, radii, rot_z=0.0, rot_y=0.0, rot_x=0.0, u_seg=14, v_seg=10):
    """Add an oriented organic ellipsoid volume to bmesh (for sculpting before voxel remesh)."""
    cx, cy, cz = center
    rx, ry, rz = radii
    q = q_euler_zxy(rz=rot_z, rx=rot_x, ry=rot_y)
    ret = bmesh.ops.create_uvsphere(bm, u_segments=u_seg, v_segments=v_seg, radius=1.0)
    for v in ret["verts"]:
        px, py, pz = v.co.x * rx, v.co.y * ry, v.co.z * rz
        qx, qy, qz = q_rot_vec(q, (px, py, pz))
        v.co.x = cx + qx
        v.co.y = cy + qy
        v.co.z = cz + qz


def build_part_object(name, build_fn, subsurf_levels=1, smooth_iters=0, smooth_factor=0.35):
    """Create a Blender mesh object via bmesh, apply Subsurf + optional smooth + outward normals."""
    mesh = bpy.data.meshes.new(name)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    build_fn(bm, uv_layer)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()

    if subsurf_levels > 0:
        mod = obj.modifiers.new("Subsurf", "SUBSURF")
        mod.levels = subsurf_levels
        mod.render_levels = subsurf_levels
        mod.uv_smooth = "PRESERVE_BOUNDARIES"
    if smooth_iters > 0:
        sm = obj.modifiers.new("Smooth", "SMOOTH")
        sm.factor = smooth_factor
        sm.iterations = smooth_iters

    # Evaluate modifiers cleanly into mesh data
    depsgraph = bpy.context.evaluated_depsgraph_get()
    eval_obj = obj.evaluated_get(depsgraph)
    eval_mesh = bpy.data.meshes.new_from_object(eval_obj)
    obj.modifiers.clear()
    old_mesh = obj.data
    obj.data = eval_mesh
    bpy.data.meshes.remove(old_mesh)

    # Ensure smooth shading and clean outward normals
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    for f in bm.faces:
        f.smooth = True
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.validate(verbose=False)
    return obj


def build_remeshed_object(
    name,
    build_fn,
    uv_fn,
    voxel_size=0.011,
    smooth_iters=6,
    smooth_factor=0.5,
    decimate_ratio=0.32,
):
    """Build intersecting anatomical volumes, weld seamlessly via Voxel Remesh, smooth, decimate, and UV-map."""
    mesh = bpy.data.meshes.new(name)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    bm = bmesh.new()
    uv_layer = bm.loops.layers.uv.new("UVMap")
    build_fn(bm, uv_layer)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()

    rem = obj.modifiers.new("VoxelRemesh", "REMESH")
    rem.mode = "VOXEL"
    rem.voxel_size = voxel_size
    rem.use_smooth_shade = True

    if smooth_iters > 0:
        sm = obj.modifiers.new("Smooth", "SMOOTH")
        sm.factor = smooth_factor
        sm.iterations = smooth_iters

    if decimate_ratio < 0.999:
        dec = obj.modifiers.new("Decimate", "DECIMATE")
        dec.decimate_type = "COLLAPSE"
        dec.ratio = decimate_ratio

    depsgraph = bpy.context.evaluated_depsgraph_get()
    eval_obj = obj.evaluated_get(depsgraph)
    eval_mesh = bpy.data.meshes.new_from_object(eval_obj)
    obj.modifiers.clear()
    old_mesh = obj.data
    obj.data = eval_mesh
    bpy.data.meshes.remove(old_mesh)

    bm = bmesh.new()
    bm.from_mesh(obj.data)
    # Remove any tiny disconnected decimation islands (< 16 vertices)
    bm.verts.ensure_lookup_table()
    visited = set()
    islands = []
    for v in bm.verts:
        if v.index in visited:
            continue
        comp = []
        stack = [v]
        visited.add(v.index)
        while stack:
            cur = stack.pop()
            comp.append(cur)
            for e in cur.link_edges:
                oth = e.other_vert(cur)
                if oth.index not in visited:
                    visited.add(oth.index)
                    stack.append(oth)
        islands.append(comp)
    drop = [v for comp in islands if len(comp) < 16 for v in comp]
    if drop:
        bmesh.ops.delete(bm, geom=drop, context="VERTS")
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    uv_layer = bm.loops.layers.uv.verify()
    for f in bm.faces:
        f.smooth = True
        fn = f.normal
        for lp in f.loops:
            lp[uv_layer].uv = uv_fn(lp.vert.co, fn)
    bm.to_mesh(obj.data)
    bm.free()
    obj.data.validate(verbose=False)
    return obj


def smooth_part_weights(obj, weight_fn, iterations=5, blend=0.55, pin_fn=None):
    """Apply deterministic Laplacian weight smoothing over the mesh vertex graph to eliminate skinning tears."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.verts.ensure_lookup_table()

    def qpos(co):
        return (round(float(co.x), 4), round(float(co.y), 4), round(float(co.z), 4))

    w_list = []
    nbrs = []
    pinned = []
    for v in bm.verts:
        pos = qpos(v.co)
        acc = {}
        for ji, w in weight_fn(pos):
            if w > 1e-6:
                acc[ji] = acc.get(ji, 0.0) + float(w)
        tot = sum(acc.values())
        if tot > 1e-8:
            acc = {ji: w / tot for ji, w in acc.items()}
        else:
            acc = {0: 1.0}
        w_list.append(acc)
        nbrs.append([e.other_vert(v).index for e in v.link_edges])
        pinned.append(bool(pin_fn(pos)) if pin_fn is not None else False)

    for _ in range(iterations):
        nxt = []
        for idx, cur in enumerate(w_list):
            ns = nbrs[idx]
            if not ns or pinned[idx]:
                nxt.append(cur)
                continue
            avg = {}
            inv_n = 1.0 / len(ns)
            for ni in ns:
                for ji, w in w_list[ni].items():
                    avg[ji] = avg.get(ji, 0.0) + w * inv_n
            merged = {}
            for ji in set(cur.keys()) | set(avg.keys()):
                val = (1.0 - blend) * cur.get(ji, 0.0) + blend * avg.get(ji, 0.0)
                if val > 1e-5:
                    merged[ji] = val
            top4 = sorted(merged.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
            tot = sum(w for _, w in top4)
            nxt.append({ji: w / tot for ji, w in top4})
        w_list = nxt

    lookup = {}
    for v, wd in zip(bm.verts, w_list):
        lookup[qpos(v.co)] = sorted(wd.items(), key=lambda kv: (-kv[1], kv[0]))
    bm.free()

    def smoothed_fn(pos):
        res = lookup.get(pos)
        return res if res is not None else weight_fn(pos)

    return smoothed_fn


def extract_skinned_mesh(parts, joints):
    """Triangulate and extract (vertices, triangles) with 4-bone normalized weights.

    parts: list of (obj, weight_fn) where weight_fn(pos_xyz) -> list of (joint_index, weight).
    Note: Blender uses Z-up internally, but we author directly in Thrum's right-handed Y-up space
    (X forward, Y up, Z right) inside Blender coordinates so no axis swap is needed for .thanim,
    and glTF export receives an explicit Y-up transform wrapper.
    """
    vertices = []
    triangles = []
    joint_count = len(joints)

    for obj, weight_fn in parts:
        bm = bmesh.new()
        bm.from_mesh(obj.data)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        uv_layer = bm.loops.layers.uv.verify()
        bm.verts.ensure_lookup_table()
        bm.faces.ensure_lookup_table()

        def qpos(co):
            return (round(float(co.x), 4), round(float(co.y), 4), round(float(co.z), 4))

        def quv(uv):
            return (round(float(uv.x), 4), round(float(uv.y), 4))

        # Deterministically split every polygon into canonical triangles independent of OpenSubdiv memory order
        raw_tris = []
        for face in bm.faces:
            loops = [(qpos(lp.vert.co), quv(lp[uv_layer].uv)) for lp in face.loops]
            n = len(loops)
            if n < 3:
                continue
            start_i = min(range(n), key=lambda i: loops[i])
            ordered = loops[start_i:] + loops[:start_i]
            for k in range(1, n - 1):
                tri = (ordered[0], ordered[k], ordered[k + 1])
                if len({tri[0][0], tri[1][0], tri[2][0]}) == 3:
                    raw_tris.append(tri)
        raw_tris.sort()

        # Deterministic smooth vertex normals summed in canonical sorted triangle order
        norm_acc = {}
        for (p0, _), (p1, _), (p2, _) in raw_tris:
            v0, v1, v2 = Vector(p0), Vector(p1), Vector(p2)
            fn = (v1 - v0).cross(v2 - v0)
            for p in (p0, p1, p2):
                if p in norm_acc:
                    norm_acc[p] = norm_acc[p] + fn
                else:
                    norm_acc[p] = fn.copy()

        # Split by (quantized_pos, quantized_uv) so UV seams stay crisp while sharing smooth normals
        vert_map = {}
        for tri in raw_tris:
            tri_idx = []
            for pos, uv in tri:
                key = (pos, uv)
                idx = vert_map.get(key)
                if idx is None:
                    n = norm_acc[pos]
                    nl = n.length
                    if nl < 1e-8:
                        n = Vector((0.0, 1.0, 0.0))
                    else:
                        n = n / nl
                    raw_w = weight_fn(pos)
                    acc = {}
                    for ji, w in raw_w:
                        if w > 1e-6:
                            assert 0 <= ji < joint_count, f"joint index {ji} out of range"
                            acc[ji] = acc.get(ji, 0.0) + float(w)
                    top4 = sorted(acc.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
                    if not top4:
                        top4 = [(0, 1.0)]
                    total = sum(w for _, w in top4)
                    j_arr = [0, 0, 0, 0]
                    w_arr = [0.0, 0.0, 0.0, 0.0]
                    for k, (ji, w) in enumerate(top4):
                        j_arr[k] = int(ji)
                        w_arr[k] = round(w / total, 6)
                    s = sum(w_arr)
                    w_arr = [w / s for w in w_arr]
                    idx = len(vertices)
                    vertices.append(
                        {
                            "position": [pos[0], pos[1], pos[2]],
                            "normal": [round(float(n.x), 4), round(float(n.y), 4), round(float(n.z), 4)],
                            "uv": [uv[0], uv[1]],
                            "joints": j_arr,
                            "weights": [round(w, 6) for w in w_arr],
                        }
                    )
                    vert_map[key] = idx
                tri_idx.append(idx)
            if len(set(tri_idx)) == 3:
                triangles.append(tri_idx)
        bm.free()

    return vertices, triangles


def create_blender_armature(name, joints):
    """Create a real Blender Armature object matching our Y-up joint hierarchy for the .blend master."""
    arm_data = bpy.data.armatures.new(name)
    arm_obj = bpy.data.objects.new(name, arm_data)
    bpy.context.collection.objects.link(arm_obj)
    bpy.context.view_layer.objects.active = arm_obj
    bpy.ops.object.mode_set(mode="EDIT")
    rest_pose = [(j["rest"][0], j["rest"][1], j["rest"][2]) for j in joints]
    world = fk_world_positions(joints, rest_pose)
    children = {i: [] for i in range(len(joints))}
    for i, j in enumerate(joints):
        if j["parent"] is not None:
            children[j["parent"]].append(i)

    edit_bones = []
    for i, j in enumerate(joints):
        eb = arm_data.edit_bones.new(j["name"])
        head = Vector(world[i][0])
        if children[i]:
            tail = sum((Vector(world[c][0]) for c in children[i]), Vector((0, 0, 0))) / len(children[i])
            if (tail - head).length < 0.03:
                tail = head + Vector((0.06, 0.0, 0.0))
        else:
            tail = head + Vector((0.06, 0.0, 0.0))
        eb.head = head
        eb.tail = tail
        if j["parent"] is not None:
            eb.parent = edit_bones[j["parent"]]
        edit_bones.append(eb)
    bpy.ops.object.mode_set(mode="OBJECT")
    return arm_obj


def attach_material_and_export(name, parts, arm_obj, albedo_path, normal_path, out_dir, joints=None):
    """Assign PBR material, bind vertex groups + Armature modifier, save .blend and export glTF 2.0."""
    mat = bpy.data.materials.new(f"{name}_mat")
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    bsdf.inputs["Roughness"].default_value = 0.82 if name == "deer" else 0.74
    bsdf.inputs["Metallic"].default_value = 0.0

    tex_node = nt.nodes.new("ShaderNodeTexImage")
    tex_node.image = bpy.data.images.load(str(albedo_path))
    tex_node.image.colorspace_settings.name = "sRGB"
    nt.links.new(tex_node.outputs["Color"], bsdf.inputs["Base Color"])

    if normal_path is not None:
        n_tex = nt.nodes.new("ShaderNodeTexImage")
        n_tex.image = bpy.data.images.load(str(normal_path))
        n_tex.image.colorspace_settings.name = "Non-Color"
        nmap = nt.nodes.new("ShaderNodeNormalMap")
        nmap.inputs["Strength"].default_value = 0.45
        nt.links.new(n_tex.outputs["Color"], nmap.inputs["Color"])
        nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])

    for obj, weight_fn in parts:
        obj.data.materials.clear()
        obj.data.materials.append(mat)
        obj.parent = arm_obj
        if joints is not None:
            vgs = [obj.vertex_groups.new(name=j["name"]) for j in joints]
            for v in obj.data.vertices:
                pos = (round(float(v.co.x), 4), round(float(v.co.y), 4), round(float(v.co.z), 4))
                acc = {}
                for ji, w in weight_fn(pos):
                    if w > 1e-6:
                        acc[ji] = acc.get(ji, 0.0) + float(w)
                top4 = sorted(acc.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
                if not top4:
                    top4 = [(0, 1.0)]
                total = sum(w for _, w in top4)
                for ji, w in top4:
                    vgs[ji].add([v.index], w / total, "REPLACE")
            arm_mod = obj.modifiers.new("Armature", "ARMATURE")
            arm_mod.object = arm_obj

    blend_path = out_dir / f"{name}_master.blend"
    bpy.ops.wm.save_as_mainfile(filepath=str(blend_path))

    # Export validated glTF 2.0 (separate .gltf + .bin, no Draco compression)
    gltf_path = out_dir / f"{name}.gltf"
    bpy.ops.export_scene.gltf(
        filepath=str(gltf_path),
        export_format="GLTF_SEPARATE",
        export_yup=False,
        export_apply=True,
        export_normals=True,
        export_texcoords=True,
        export_materials="EXPORT",
        export_draco_mesh_compression_enable=False,
    )
    return blend_path, gltf_path
