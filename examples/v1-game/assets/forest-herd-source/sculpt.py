"""Blender side of the herd's recipes: shaping, unwrapping, painting, binding and saving a skin."""
import json
import math
from pathlib import Path
import sys

import bmesh
import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree
import numpy as np

# The first delivery's recipe keeps the mesh, armature and PNG tools both deliveries use.
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "forest-fauna-source"))
from mesh_utils import (  # noqa: E402
    add_loft_to_bm, build_part_object, build_remeshed_object,
    create_blender_armature, reset_scene, write_png_rgba)

__all__ = ["add_ellipsoid_to_bm", "add_loft_to_bm", "build_part_object", "build_remeshed_object", "reset_scene"]


def spline(stations, count):
    """`stations` as rows, resampled through a Catmull-Rom curve at `count` even steps."""
    a = np.array(stations, dtype=float)
    d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(a[:, :2], axis=0), axis=1))]
    out = []
    for s in np.linspace(0, d[-1], count):
        i = min(int(np.searchsorted(d, s, side="right")) - 1, len(a) - 2)
        u = (s - d[i]) / (d[i + 1] - d[i])
        p0, p1, p2, p3 = a[max(i - 1, 0)], a[i], a[i + 1], a[min(i + 2, len(a) - 1)]
        out.append(0.5 * (2 * p1 + (p2 - p0) * u + (2 * p0 - 5 * p1 + 4 * p2 - p3) * u ** 2
                          + (3 * p1 - p0 - 3 * p2 + p3) * u ** 3))
    return np.array(out)


def add_ellipsoid_to_bm(bm, center, radii, rot_z=0.0, u_seg=14, v_seg=10):
    """An ellipsoid turned about Z. Blender's own sphere numbers its vertices differently from run to run."""
    c, s = math.cos(rot_z), math.sin(rot_z)

    def at(up, round_):
        x = radii[0] * math.sin(up) * math.cos(round_)
        y = radii[1] * math.sin(up) * math.sin(round_)
        return bm.verts.new((center[0] + c * x - s * y, center[1] + s * x + c * y, center[2] + radii[2] * math.cos(up)))

    top, bottom = at(0.0, 0.0), at(math.pi, 0.0)
    rings = [[at(math.pi * v / v_seg, math.tau * u / u_seg) for u in range(u_seg)] for v in range(1, v_seg)]
    for u in range(u_seg):
        w = (u + 1) % u_seg
        bm.faces.new((top, rings[0][u], rings[0][w]))
        bm.faces.new((bottom, rings[-1][w], rings[-1][u]))
        for a, b in zip(rings, rings[1:]):
            bm.faces.new((a[u], b[u], b[w], a[w]))


def tube(bm, uv, stations, count, sides=20, z=0.0, shape=None):
    """A tube in the animal's long plane: rows of x, y, radius across the axis in the plane and
    radius to the side. `shape` maps an angle round the ring to a side scale."""
    rows = spline(stations, count)
    rings = []
    for i, (x, y, r, w) in enumerate(rows):
        a, b = rows[max(i - 1, 0)], rows[min(i + 1, count - 1)]
        d = np.array([b[0] - a[0], b[1] - a[1]])
        d /= np.linalg.norm(d)
        ring = []
        for j in range(sides):
            t = math.tau * j / sides
            up, side = math.sin(t), math.cos(t)
            if shape is not None:
                side *= shape(up)
            ring.append((x - d[1] * up * r, y + d[0] * up * r, z + side * w))
        rings.append(ring)
    add_loft_to_bm(bm, rings, uv, (0, 1), (0, 1))


def leaf(bm, uv, root, tip, across, width, cup, thick, rows=9, columns=7, outline=None):
    """A cupped leaf from `root` to `tip`, open towards the side its `cup` bends away from."""
    root, tip, across = Vector(root), Vector(tip), Vector(across).normalized()
    axis = (tip - root).normalized()
    across = (across - axis * across.dot(axis)).normalized()
    out = axis.cross(across).normalized()
    outline = outline or (lambda v: math.sin(math.pi * (0.10 + 0.90 * v) ** 0.8) ** 0.75)
    sheets = []
    for face in (1, -1):
        grid = []
        for i in range(rows):
            v = i / (rows - 1)
            w = max(width * outline(v), 0.0015)
            line = []
            for j in range(columns):
                s = 2 * j / (columns - 1) - 1
                edge = 1 - s * s
                depth = -cup * edge * math.sin(math.pi * min(1.0, 0.15 + 0.85 * v) ** 0.8)
                line.append(bm.verts.new(root + (tip - root) * v + across * (s * w)
                                         + out * (depth + face * thick * (0.25 + 0.75 * edge) * (1 - 0.7 * v))))
            grid.append(line)
        sheets.append(grid)
    front, back = sheets
    def quad(*v):
        f = bm.faces.new(v)
        f.smooth = True
    for i in range(rows - 1):
        for j in range(columns - 1):
            quad(front[i][j], front[i][j + 1], front[i + 1][j + 1], front[i + 1][j])
            quad(back[i][j], back[i + 1][j], back[i + 1][j + 1], back[i][j + 1])
        for j, flip in ((0, False), (columns - 1, True)):
            v = (front[i][j], front[i + 1][j], back[i + 1][j], back[i][j])
            quad(*(reversed(v) if flip else v))
    for i, flip in ((0, True), (rows - 1, False)):
        for j in range(columns - 1):
            v = (front[i][j], front[i][j + 1], back[i][j + 1], back[i][j])
            quad(*(reversed(v) if flip else v))


def tine(bm, uv, points, sides=9, count=14):
    """A tapering horn through `(position, radius)` points."""
    rows = np.array([(*p, r) for p, r in points], dtype=float)
    d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(rows[:, :3], axis=0), axis=1))]
    d /= d[-1]
    s = np.linspace(0, 1, count)
    # A cubic through few points, by Lagrange-free Catmull-Rom on the 3-D polyline.
    out = []
    for q in s:
        i = min(int(np.searchsorted(d, q, side="right")) - 1, len(rows) - 2)
        u = (q - d[i]) / (d[i + 1] - d[i])
        p0, p1, p2, p3 = rows[max(i - 1, 0)], rows[i], rows[i + 1], rows[min(i + 2, len(rows) - 1)]
        out.append(0.5 * (2 * p1 + (p2 - p0) * u + (2 * p0 - 5 * p1 + 4 * p2 - p3) * u ** 2 + (3 * p1 - p0 - 3 * p2 + p3) * u ** 3))
    out = np.array(out)
    side = Vector((1, 0, 0))
    rings = []
    for i in range(count):
        t = Vector(out[min(i + 1, count - 1), :3] - out[max(i - 1, 0), :3]).normalized()
        side = (side - t * side.dot(t)).normalized()
        other = t.cross(side)
        c, r = Vector(out[i, :3]), max(out[i, 3], 0.0012)
        rings.append([tuple(c + (side * math.cos(a) + other * math.sin(a)) * r)
                      for a in (math.tau * k / sides for k in range(sides))])
    add_loft_to_bm(bm, rings, uv, (0, 1), (0, 1))


def step(u):
    u = max(0.0, min(1.0, u))
    return u * u * (3 - 2 * u)


def unwrap(co, tris, margin, room=1.0):
    """Each triangle's texture corners: patches that face one way, laid flat and packed in rows.
    Blender's own smart projection packs equal patches in a different order from run to run.
    They fill the texture up to `room` of its height."""
    a, b, c = (co[tris[:, k]] for k in range(3))
    area = np.cross(b - a, c - a)
    face = area / np.maximum(np.linalg.norm(area, axis=1, keepdims=True), 1e-15)
    beside = [[] for _ in tris]
    edges = {}
    for i, t in enumerate(tris.tolist()):
        for k in range(3):
            edges.setdefault((min(t[k], t[k - 1]), max(t[k], t[k - 1])), []).append(i)
    for ends in edges.values():
        for i in ends:
            beside[i] += [j for j in ends if j != i]
    # The flanks first, so the seams run along the back and the belly.
    patch, patches = np.full(len(tris), -1), []
    for axis, least in (((0, 0, 1), 0.45), ((0, 0, -1), 0.45), ((0, 1, 0), 0.45), ((0, -1, 0), 0.45),
                        ((1, 0, 0), -2.0), ((-1, 0, 0), -2.0)):
        facing = face @ np.array(axis, float) > least
        for seed in range(len(tris)):
            if patch[seed] >= 0 or not facing[seed]:
                continue
            patch[seed], members = len(patches), [seed]
            for i in members:
                for j in beside[i]:
                    if patch[j] < 0 and facing[j]:
                        patch[j] = len(patches)
                        members.append(j)
            patches.append(members)
    flat, sizes = np.zeros((len(tris), 3, 2)), []
    for members in patches:
        n = area[members].sum(0)
        n /= max(np.linalg.norm(n), 1e-15)
        u = np.cross((0, 1, 0) if abs(n[1]) < 0.9 else (1, 0, 0), n)
        u /= np.linalg.norm(u)
        at = co[tris[members]] @ np.stack([u, np.cross(n, u)], 1)
        spread = at.reshape(-1, 2) - at.reshape(-1, 2).mean(0)
        angle = 0.5 * math.atan2(2 * (spread[:, 0] * spread[:, 1]).sum(), (spread[:, 0] ** 2 - spread[:, 1] ** 2).sum())
        turned = at @ np.array([[math.cos(angle), -math.sin(angle)], [math.sin(angle), math.cos(angle)]])
        turned -= turned.reshape(-1, 2).min(0)
        flat[members] = turned
        sizes.append(turned.reshape(-1, 2).max(0))
    order = sorted(range(len(patches)), key=lambda i: (-round(sizes[i][1], 4), -round(sizes[i][0], 4), i))

    def rows(scale):
        x = y = margin
        row, places = 0.0, {}
        for i in order:
            w, h = sizes[i] * scale
            if x + w + margin > 1:
                x, y, row = margin, y + row + margin, 0.0
            places[i] = (x, y)
            x, row = x + w + margin, max(row, h)
            if x > 1 or y + row + margin > room:
                return None
        return places

    low, high = 0.0, 8.0
    for _ in range(24):
        middle = (low + high) / 2
        low, high = (middle, high) if rows(middle) else (low, middle)
    places = rows(low)
    return flat * low + np.array([places[i] for i in patch])[:, None]


class Skin:
    """Parts joined to one mesh, unwrapped, with weights and a painted coat."""

    def __init__(self, name, parts, joints, margin=0.004, room=1.0):
        """`parts` is a list of `(object, weights, rounds, hold)`: `weights` maps a position to
        `{joint: weight}`, smoothed over the part's surface `rounds` times except where `hold`."""
        self.name, self.joints = name, joints
        self.weights = []
        self.part = []
        for index, (obj, weights, rounds, hold) in enumerate(parts):
            self.weights += self._weigh(obj, weights, rounds, hold)
            self.part += [index] * len(obj.data.vertices)
        # Joined here, because Blender's own join takes the parts in an order that varies.
        points, faces = [], []
        for obj, *_ in parts:
            faces += [[len(points) + v for v in p.vertices] for p in obj.data.polygons]
            points += [tuple(v.co) for v in obj.data.vertices]
            bpy.data.objects.remove(obj)
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(points, [], faces)
        mesh.uv_layers.new(name="UVMap")
        mesh.polygons.foreach_set("use_smooth", [True] * len(faces))
        self.obj = bpy.data.objects.new(name, mesh)
        bpy.context.collection.objects.link(self.obj)
        for obj in bpy.context.selected_objects:
            obj.select_set(False)
        self.obj.select_set(True)
        bpy.context.view_layer.objects.active = self.obj
        assert len(mesh.vertices) == len(self.part)
        bpy.ops.object.mode_set(mode="EDIT")
        bpy.ops.mesh.select_all(action="SELECT")
        bpy.ops.mesh.quads_convert_to_tris(quad_method="FIXED", ngon_method="CLIP")
        bpy.ops.object.mode_set(mode="OBJECT")
        self.fur = None
        self._read(margin, room)

    @staticmethod
    def _weigh(obj, weights, rounds, hold):
        mesh = obj.data
        around = [[] for _ in mesh.vertices]
        for e in mesh.edges:
            a, b = e.vertices
            around[a].append(b)
            around[b].append(a)
        points = [tuple(v.co) for v in mesh.vertices]
        now = []
        for p in points:
            w = {j: float(x) for j, x in weights(p).items() if x > 1e-6}
            total = sum(w.values())
            now.append({j: x / total for j, x in w.items()})
        free = [not (hold and hold(p)) and bool(n) for p, n in zip(points, around)]
        for _ in range(rounds):
            after = []
            for i, own in enumerate(now):
                if not free[i]:
                    after.append(own)
                    continue
                mixed = {j: 0.4 * w for j, w in own.items()}
                share = 0.6 / len(around[i])
                for n in around[i]:
                    for j, w in now[n].items():
                        mixed[j] = mixed.get(j, 0) + share * w
                after.append(mixed)
            now = after
        out = []
        for w in now:
            top = sorted(w.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
            total = sum(x for _, x in top)
            out.append([(j, x / total) for j, x in top])
        return out

    def _read(self, margin, room):
        mesh = self.obj.data
        mesh.calc_loop_triangles()
        n = len(mesh.vertices)
        co = np.empty(n * 3)
        mesh.vertices.foreach_get("co", co)
        self.co = co.reshape(-1, 3)
        tris = np.array([t.loops for t in mesh.loop_triangles])
        loops = np.array([l.vertex_index for l in mesh.loops])
        self.tri_v = loops[tris]
        self.tri_uv = unwrap(self.co, self.tri_v, margin, room)
        uv = np.zeros((len(mesh.loops), 2))
        uv[tris] = self.tri_uv
        mesh.uv_layers.active.data.foreach_set("uv", uv.ravel())
        a, b, c = (self.co[self.tri_v[:, k]] for k in range(3))
        face = np.cross(b - a, c - a)
        normal = np.zeros((n, 3))
        for k in range(3):
            np.add.at(normal, self.tri_v[:, k], face)
        self.normal = normal / np.maximum(np.linalg.norm(normal, axis=1, keepdims=True), 1e-12)

    def grow(self, count, blade, room):
        """Fur as geometry: `count` blades over the surface, each one thin triangle. For its root's
        positions, normals and parts, `blade` gives how thickly blades grow, the way they lie, their
        length and width in metres, and how steeply they stand. Every blade moves with the skin under
        it, and is shaded by that skin's normal, so the coat keeps the body's form. Its colour is its
        own cell of the texture above `room`, dark at the root and pale at the tip."""
        chance = np.random.RandomState(20261223)
        a, b, c = (self.co[self.tri_v[:, k]] for k in range(3))
        area = np.linalg.norm(np.cross(b - a, c - a), axis=1) / 2
        parts = np.array(self.part)[self.tri_v[:, 0]]
        middle = (a + b + c) / 3
        flat = np.cross(b - a, c - a) / np.maximum(2 * area, 1e-15)[:, None]
        thick = area * blade(middle, flat, parts)[0]
        total = np.cumsum(thick)
        on = np.searchsorted(total, (np.arange(count) + chance.rand(count)) / count * total[-1], side="right")
        on = np.minimum(on, len(total) - 1)
        u, v = chance.rand(count), chance.rand(count)
        over = u + v > 1
        u, v = np.where(over, 1 - u, u), np.where(over, 1 - v, v)
        share = np.stack([1 - u - v, u, v], 1)
        corner = self.tri_v[on]
        root = np.einsum("ij,ijk->ik", share, self.co[corner])
        normal = np.einsum("ij,ijk->ik", share, self.normal[corner])
        normal /= np.maximum(np.linalg.norm(normal, axis=1, keepdims=True), 1e-12)
        # A blade carries at most four joints. Where its triangle moves with more, dropping some would
        # sink it into the moving skin, so it grows from the nearest corner and moves exactly with that.
        weights = []
        for i, (tri, part_of) in enumerate(zip(corner, share)):
            w = {}
            for v, k in zip(tri, part_of):
                for j, x in self.weights[v]:
                    w[j] = w.get(j, 0) + k * x
            top = sorted(w.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
            whole = sum(x for _, x in top)
            if whole < 0.985 * sum(w.values()):
                near = int(np.argmax(part_of))
                share[i] = np.eye(3)[near]
                root[i], normal[i] = self.co[tri[near]], self.normal[tri[near]]
                top, whole = self.weights[tri[near]], sum(x for _, x in self.weights[tri[near]])
            weights.append([(j, x / whole) for j, x in top])
        # Neighbours on the body are neighbours in the texture, so its smaller levels stay true.
        cell = np.floor((root - self.co.min(0)) / 0.04).astype(int)
        order = np.lexsort((cell[:, 0], cell[:, 1], cell[:, 2], parts[on]))
        on, share, corner, root, normal = on[order], share[order], corner[order], root[order], normal[order]
        weights = [weights[i] for i in order]
        _, lie, length, width, stand = blade(root, normal, parts[on])
        lie = lie + 0.30 * (chance.rand(count, 3) - 0.5)
        lie -= normal * (lie * normal).sum(1, keepdims=True)
        lie /= np.maximum(np.linalg.norm(lie, axis=1, keepdims=True), 1e-9)
        length = length * (0.65 + 0.7 * chance.rand(count))
        stand = stand * (0.5 + chance.rand(count))
        along = lie * np.cos(stand)[:, None] + normal * np.sin(stand)[:, None]
        # Turned about its own length, so some face the eye wherever the outline is.
        roll = (chance.rand(count) - 0.5) * 2.6
        across = np.cross(normal, along)
        across /= np.maximum(np.linalg.norm(across, axis=1, keepdims=True), 1e-9)
        across = across * np.cos(roll)[:, None] + np.cross(along, across) * np.sin(roll)[:, None]
        half = across * (width / 2)[:, None]
        base = root - normal * 0.0018
        points = np.stack([base - half, base + half, base + along * length[:, None]], 1)
        first = len(self.co)
        columns = 512
        rows = -(-count // columns)
        at = np.arange(count)
        cx, cy = (at % columns + 0.5) / columns, at // columns
        tall = (1 - room) / rows
        low, high = room + (cy + 0.12) * tall, room + (cy + 0.88) * tall
        uv = np.stack([np.stack([cx, low], 1), np.stack([cx, low], 1), np.stack([cx, high], 1)], 1)
        # The tip moves with the skin under the tip, so a blade lies on skin that stretches or shears.
        tree = KDTree(first)
        for i, p in enumerate(self.co):
            tree.insert(p, i)
        tree.balance()
        mixed = []
        for w, tip, up, part in zip(weights, points[:, 2], normal * (length * np.sin(stand))[:, None], parts[on]):
            _, near, away = tree.find(tip - up)
            follows = away < 0.012 and self.part[near] == part
            mixed += [w, w, self.weights[near] if follows else w]
        self.skinned = first, len(self.tri_v)
        self.fur = dict(root=root, normal=normal, part=parts[on], share=share, corner=corner, columns=columns,
                        rows=rows, room=room, tone=chance.rand(count), tip=chance.rand(count))
        self.weights += mixed
        self.part += [int(q) for q in np.repeat(parts[on], 3)]
        self.co = np.concatenate([self.co, points.reshape(-1, 3)])
        # A blade past the outline grows on skin that faces away, and would be black against the lit coat:
        # part of its normal is the blade's own outer side, and part the sky, since light comes through hair.
        outer = np.cross(points[:, 2] - points[:, 0], points[:, 1] - points[:, 0])
        outer /= np.maximum(np.linalg.norm(outer, axis=1, keepdims=True), 1e-12)
        soft = normal + 0.7 * outer + np.array((0.0, 0.35, 0.0))
        soft /= np.maximum(np.linalg.norm(soft, axis=1, keepdims=True), 1e-9)
        self.normal = np.concatenate([self.normal, np.repeat(soft, 3, axis=0)])
        self.tri_v = np.concatenate([self.tri_v, first + np.arange(3 * count).reshape(-1, 3)])
        self.tri_uv = np.concatenate([self.tri_uv, uv])
        mesh = bpy.data.meshes.new(self.name)
        mesh.from_pydata(self.co.tolist(), [], self.tri_v.tolist())
        mesh.uv_layers.new(name="UVMap").data.foreach_set("uv", self.tri_uv.ravel())
        mesh.polygons.foreach_set("use_smooth", [True] * len(self.tri_v))
        old, self.obj.data = self.obj.data, mesh
        bpy.data.meshes.remove(old)

    def _comb(self, image, colour, light):
        """Paint each blade's cell."""
        f, size = self.fur, image.shape[0]
        lit = np.einsum("ij,ij->i", f["share"], light[f["corner"]])
        base = colour(f["root"], f["normal"], f["part"], np.clip(lit, 0, 1))
        wide = size // f["columns"]
        tall = (1 - f["room"]) * size / f["rows"]
        for y in range(size - int(round(f["room"] * size))):
            row = min(int(y / tall), f["rows"] - 1)
            up = min(max((y + 0.5) / tall - row, 0), 1)
            here = slice(row * f["columns"], (row + 1) * f["columns"])
            tone = 0.90 + 0.20 * f["tone"][here]
            # A hair is dark at its root, pale below the tip, and on some the tip itself is dark.
            band = tone * (0.84 + 0.26 * up) * np.where(f["tip"][here] < 0.30, 1 - 0.25 * max(0, up - 0.62) / 0.38, 1)
            line = base[here] * band[:, None]
            image[size - 1 - int(round(f["room"] * size)) - y, : len(line) * wide] = np.repeat(line, wide, axis=0)

    def shade(self, rays=40, reach=0.35):
        """How open each vertex is to the light, from rays over its own surface at rest."""
        points, faces = self.skinned if self.fur else (len(self.co), len(self.tri_v))
        tree = BVHTree.FromPolygons([tuple(p) for p in self.co[:points]],
                                    [tuple(int(i) for i in t) for t in self.tri_v[:faces]])
        golden = math.pi * (3 - math.sqrt(5))
        dirs = []
        for i in range(rays):
            y = 1 - 2 * (i + 0.5) / rays
            r = math.sqrt(1 - y * y)
            dirs.append(Vector((r * math.cos(i * golden), y, r * math.sin(i * golden))))
        out = np.ones(len(self.co))
        for i, (p, n) in enumerate(zip(self.co[:points], self.normal)):
            n = Vector(n)
            o = Vector(p) + n * 0.003
            hit = total = 0.0
            for d in dirs:
                c = d.dot(n)
                if c > 0.05:
                    total += c
                    distance = tree.ray_cast(o, d, reach)[3]
                    if distance is not None:
                        hit += c * (1 - distance / reach)
            out[i] = 1 - hit / total if total else 1
        return out

    def paint(self, path, size, colour):
        """Rasterise the surface into its unwrapping and paint each texel with
        `colour(position, normal, part, open)`, sRGB in 0 to 1."""
        light = self.shade()
        position = np.zeros((size, size, 3), np.float32)
        normal = np.zeros((size, size, 3), np.float32)
        open_ = np.ones((size, size), np.float32)
        part = np.full((size, size), -1, np.int16)
        parts = np.array(self.part)
        px = np.stack([self.tri_uv[..., 0], 1 - self.tri_uv[..., 1]], -1) * size
        surface = self.skinned[1] if self.fur else len(self.tri_v)
        for v, q in zip(self.tri_v[:surface], px):
            x0, y0 = np.maximum(np.floor(q.min(0) - 1.5).astype(int), 0)
            x1, y1 = np.minimum(np.ceil(q.max(0) + 1.5).astype(int), size)
            det = (q[1, 0] - q[0, 0]) * (q[2, 1] - q[0, 1]) - (q[2, 0] - q[0, 0]) * (q[1, 1] - q[0, 1])
            if abs(det) < 1e-9 or x1 <= x0 or y1 <= y0:
                continue
            gx, gy = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
            b = ((gx - q[0, 0]) * (q[2, 1] - q[0, 1]) - (q[2, 0] - q[0, 0]) * (gy - q[0, 1])) / det
            c = ((q[1, 0] - q[0, 0]) * (gy - q[0, 1]) - (gx - q[0, 0]) * (q[1, 1] - q[0, 1])) / det
            a = 1 - b - c
            # A texel's border either side of an edge, so filtering never reaches bare texture.
            slack = 1.2 / math.sqrt(abs(det))
            inside = (a >= -slack) & (b >= -slack) & (c >= -slack)
            exact = (a >= 0) & (b >= 0) & (c >= 0)
            inside &= exact | (part[y0:y1, x0:x1] < 0)
            w = np.stack([a, b, c], -1)[inside]
            position[y0:y1, x0:x1][inside] = w @ self.co[v]
            normal[y0:y1, x0:x1][inside] = w @ self.normal[v]
            open_[y0:y1, x0:x1][inside] = w @ light[v]
            part[y0:y1, x0:x1][inside] = parts[v[0]]
        image = np.zeros((size, size, 3), np.float32)
        on = part >= 0
        n = normal[on] / np.maximum(np.linalg.norm(normal[on], axis=1, keepdims=True), 1e-6)
        image[on] = colour(position[on], n, part[on], np.clip(open_[on], 0, 1))
        filled = on.copy()
        for _ in range(10):
            for axis, way in ((0, 1), (0, -1), (1, 1), (1, -1)):
                near, had = np.roll(image, way, axis), np.roll(filled, way, axis)
                new = had & ~filled
                image[new] = near[new]
                filled |= new
        image[~filled] = image[on].mean(0)
        if self.fur:
            self._comb(image, colour, light)
        rgba = np.full((size, size, 4), 255, np.uint8)
        rgba[..., :3] = np.clip(image * 255 + 0.5, 0, 255).astype(np.uint8)
        write_png_rgba(path, rgba)

    def cooked_source(self):
        """Vertices and triangles as the cooker's `.thanim` source holds them."""
        vertices, triangles, seen = [], [], {}
        for v, uv in zip(self.tri_v, self.tri_uv):
            triangle = []
            for i, (s, t) in zip(v, uv):
                key = (int(i), round(float(s), 5), round(float(1 - t), 5))
                if key not in seen:
                    seen[key] = len(vertices)
                    joints = [j for j, _ in self.weights[i]] + [0] * (4 - len(self.weights[i]))
                    weights = [round(w, 5) for _, w in self.weights[i]] + [0.0] * (4 - len(self.weights[i]))
                    weights[0] = round(weights[0] + 1 - sum(weights), 5)
                    vertices.append(dict(position=[round(float(c), 5) for c in self.co[i]],
                                         normal=[round(float(c), 5) for c in self.normal[i]],
                                         uv=[key[1], key[2]], joints=joints, weights=weights))
                triangle.append(seen[key])
            if len(set(triangle)) == 3:
                triangles.append(triangle)
        return vertices, triangles


def bone_matrix(entry):
    t, q, s = entry
    x, y, z, w = q
    m = np.eye(4)
    m[:3, :3] = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                          [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                          [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]) * np.array(s)
    m[:3, 3] = t
    return m


def save_master(path, name, joints, skins, clips):
    """The editable `.blend`: the armature, each skin bound to it by vertex group and modifier with
    its coat, and each clip as an action keyed at the rate it was authored."""
    from mathutils import Matrix
    rig = create_blender_armature(f"{name}_rig", joints)
    for skin, coat in skins:
        material = bpy.data.materials.new(f"{skin.name}_coat")
        material.use_nodes = True
        nodes = material.node_tree
        image = nodes.nodes.new("ShaderNodeTexImage")
        image.image = bpy.data.images.load(str(coat))
        image.image.filepath = f"//source/herd/{Path(coat).name}"
        nodes.links.new(image.outputs["Color"], nodes.nodes["Principled BSDF"].inputs["Base Color"])
        nodes.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.85
        skin.obj.data.materials.clear()
        skin.obj.data.materials.append(material)
        skin.obj.parent = rig
        groups = [skin.obj.vertex_groups.new(name=j["name"]) for j in joints]
        for i, weights in enumerate(skin.weights):
            for j, w in weights:
                groups[j].add([i], w, "REPLACE")
        modifier = skin.obj.modifiers.new("Armature", "ARMATURE")
        modifier.object = rig
    rest = [bone_matrix(j["rest"]) for j in joints]
    bind = []
    for j, m in zip(joints, rest):
        bind.append(m if j["parent"] is None else bind[j["parent"]] @ m)
    bones = [np.array(rig.data.bones[j["name"]].matrix_local) for j in joints]
    # A bone's own frame differs from its joint's: carry each joint's motion into it.
    into = [np.linalg.inv(b) @ g for b, g in zip(bones, bind)]
    bpy.context.scene.render.fps = 60
    for clip, (seconds, frames) in clips.items():
        action = bpy.data.actions.new(clip)
        action.use_fake_user = True
        rig.animation_data_create()
        rig.animation_data.action = action
        local = np.array([[bone_matrix(e) for e in frame] for frame in frames])
        times = np.arange(len(frames)) * (seconds * 60 / (len(frames) - len(frames) % 2))
        for i, j in enumerate(joints):
            bone = rig.pose.bones[j["name"]]
            bone.rotation_mode = "QUATERNION"
            delta = np.einsum("ij,njk,kl->nil", into[i] @ np.linalg.inv(rest[i]), local[:, i], np.linalg.inv(into[i]))
            rows = []
            last = None
            for m in delta:
                t, q, s = Matrix(m.tolist()).decompose()
                if last is not None and q.dot(last) < 0:
                    q.negate()
                last = q
                rows.append((*t, *q, *s))
            rows = np.array(rows)
            for prop, first, count in (("location", 0, 3), ("rotation_quaternion", 3, 4), ("scale", 7, 3)):
                values = rows[:, first:first + count]
                if np.ptp(values, axis=0).max() < 1e-7 and prop != "rotation_quaternion":
                    if np.allclose(values[0], 1 if prop == "scale" else 0, atol=1e-7):
                        continue
                bone.keyframe_insert(prop, frame=0)
                for k in range(count):
                    curve = action.fcurve_ensure_for_datablock(rig, bone.path_from_id(prop), index=k)
                    curve.keyframe_points.clear()
                    curve.keyframe_points.add(len(frames))
                    curve.keyframe_points.foreach_set("co", np.c_[times, values[:, k]].ravel())
                    curve.update()
    bpy.ops.wm.save_as_mainfile(filepath=str(path), compress=True)


def write_source(path, joints, skin, seconds, poses):
    """A `.thanim` source: the skeleton, one skin and one clip."""
    vertices, triangles = skin.cooked_source()
    path.write_text(json.dumps(dict(joints=joints, vertices=vertices, triangles=triangles,
                                    convention="in_place", duration=seconds, poses=rounded(poses)),
                               separators=(",", ":")))
    return dict(vertices=len(vertices), triangles=len(triangles))


def rounded(poses):
    return [[[[round(float(x), 6) for x in part] for part in joint] for joint in frame] for frame in poses]


# Noise for the coats: smooth values on a lattice, hashed so every build paints the same coat.
def noise(p):
    base = np.floor(p).astype(np.int64)
    f = p - base
    f = f * f * (3 - 2 * f)
    out = 0
    for corner in range(8):
        o = np.array([corner & 1, corner >> 1 & 1, corner >> 2 & 1])
        q = (base + o).astype(np.uint32)
        h = q[:, 0] * np.uint32(374761393) + q[:, 1] * np.uint32(668265263) + q[:, 2] * np.uint32(2147483647)
        h = (h ^ (h >> np.uint32(13))) * np.uint32(1274126177)
        h = (h ^ (h >> np.uint32(16))) & np.uint32(0xFFFF)
        w = np.prod(np.where(o, f, 1 - f), axis=1)
        out = out + w * (h / 65535.0)
    return out


def cloud(p, octaves=4):
    total, size, norm = 0, 1.0, 0
    for i in range(octaves):
        total = total + size * noise(p * 2 ** i + 17.3 * i)
        norm += size
        size *= 0.5
    return total / norm


def ramp(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def blend(colour, other, amount):
    return colour + (np.asarray(other) - colour) * np.asarray(amount)[..., None]
