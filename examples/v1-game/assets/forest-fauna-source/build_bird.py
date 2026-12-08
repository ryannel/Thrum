"""Build the editable Woodland Red-Tailed Hawk master, textures, glTF, and named clips in Blender 5.2.3 LTS."""
import json
import math
from pathlib import Path

import bmesh
from mathutils import Vector
import numpy as np

from mesh_utils import (
    IDENT_Q,
    ONE_S,
    add_ellipsoid_to_bm,
    add_loft_to_bm,
    attach_material_and_export,
    build_part_object,
    build_remeshed_object,
    create_blender_armature,
    extract_skinned_mesh,
    fk_world_positions,
    lerp,
    q_axis,
    q_euler_zxy,
    q_rot_vec,
    q_slerp,
    reset_scene,
    smooth_part_weights,
    smootherstep,
    smoothstep,
    write_png_rgba,
)

KEY_RATE = 60
TAKEOFF_DUR = 1.8
FLAP_DUR = 0.70   # Exact 42 frames at 60 Hz (zero fractional cadence error!)
GLIDE_DUR = 2.0
AUDITION_DUR = 8.6

# Side-projection UV bounds for the unified voxel-remeshed hawk body (u in [0.02..0.33], v in [0.03..0.97])
HB_X_MIN, HB_X_MAX = -0.22, 0.36
HB_Y_MIN, HB_Y_MAX = 0.11, 0.39
HB_U_MIN, HB_U_MAX = 0.02, 0.33
HB_V_MIN, HB_V_MAX = 0.03, 0.97


def _hawk_body_uv(co, _normal):
    u = HB_U_MIN + (HB_U_MAX - HB_U_MIN) * max(0.0, min(1.0, (co.x - HB_X_MIN) / (HB_X_MAX - HB_X_MIN)))
    v = HB_V_MAX - (HB_V_MAX - HB_V_MIN) * max(0.0, min(1.0, (co.y - HB_Y_MIN) / (HB_Y_MAX - HB_Y_MIN)))
    return (u, v)


def generate_bird_textures(out_dir: Path):
    """Generate deterministic 1024x1024 sRGB woodland hawk plumage and linear feather-barb normal map."""
    size = 1024
    y_idx, x_idx = np.mgrid[0:size, 0:size].astype(np.float32)
    u = x_idx / size
    v = y_idx / size  # wgpu/glTF top-left UV origin: v=0 top row, v=1 bottom row

    barb = np.sin(u * 520.0 + v * 140.0) * 0.5 + 0.5
    scallop = np.sin(u * 78.0) * np.sin(v * 105.0) * 0.5 + 0.5
    streak = np.sin(u * 145.0 + np.sin(v * 28.0) * 1.4) * 0.5 + 0.5

    r = np.zeros((size, size), dtype=np.float32)
    g = np.zeros((size, size), dtype=np.float32)
    b = np.zeros((size, size), dtype=np.float32)

    # Region 1 [0.00..0.35]: Unified hawk body mapped to rest (x, y)
    wx = HB_X_MIN + (HB_X_MAX - HB_X_MIN) * np.clip((u - HB_U_MIN) / (HB_U_MAX - HB_U_MIN), 0.0, 1.0)
    wy = HB_Y_MIN + (HB_Y_MAX - HB_Y_MIN) * np.clip((HB_V_MAX - v) / (HB_V_MAX - HB_V_MIN), 0.0, 1.0)

    # Dorsal dark umber-brown mantle/rump/crown vs creamy-buff breast with dark raptor belly band
    split_y = np.interp(
        wx,
        [-0.22, -0.13, 0.02, 0.14, 0.22, 0.30],
        [0.210, 0.216, 0.246, 0.278, 0.312, 0.326],
    ).astype(np.float32)
    back_t = np.clip((wy - split_y) / 0.030, 0.0, 1.0)
    belly_band = np.exp(-((wx - 0.01) / 0.075) ** 2) * (streak > 0.58).astype(np.float32) * (1.0 - back_t)
    breast_r = (0.88 - 0.48 * belly_band) + 0.04 * barb
    breast_g = (0.81 - 0.50 * belly_band) + 0.04 * barb
    breast_b = (0.68 - 0.45 * belly_band) + 0.03 * barb

    mantle_r = 0.27 + 0.09 * scallop + 0.04 * barb
    mantle_g = 0.19 + 0.07 * scallop + 0.03 * barb
    mantle_b = 0.13 + 0.05 * scallop + 0.02 * barb

    br = breast_r * (1.0 - back_t) + mantle_r * back_t
    bg = breast_g * (1.0 - back_t) + mantle_g * back_t
    bb = breast_b * (1.0 - back_t) + mantle_b * back_t

    # Yellow cere at beak base (wx in 0.285..0.308) and dark slate hooked beak (wx > 0.308)
    cere = np.clip((wx - 0.286) / 0.010, 0.0, 1.0) * np.clip((0.312 - wx) / 0.008, 0.0, 1.0) * (wy > 0.305).astype(np.float32)
    beak = np.clip((wx - 0.306) / 0.008, 0.0, 1.0)
    br = br * (1.0 - cere) + 0.86 * cere
    bg = bg * (1.0 - cere) + 0.69 * cere
    bb = bb * (1.0 - cere) + 0.16 * cere
    br = br * (1.0 - beak) + 0.11 * beak
    bg = bg * (1.0 - beak) + 0.11 * beak
    bb = bb * (1.0 - beak) + 0.12 * beak

    m1 = u < 0.35
    r[m1], g[m1], b[m1] = br[m1], bg[m1], bb[m1]

    # Region 2 [0.35..0.68]: Broad wings (rich mottled dark-umber coverts -> subtle barred remiges -> dark primary tips)
    m2 = (u >= 0.35) & (u < 0.68)
    wu = (u - 0.35) / 0.33  # spanwise 0..1
    shafts = np.abs(np.sin(wu * 36.0 * math.pi)) ** 0.25
    bars = np.sin(v * 34.0 + wu * 2.5) * 0.5 + 0.5
    covert_t = np.clip((0.52 - v) / 0.16, 0.0, 1.0)
    tip_t = np.clip((v - 0.74) / 0.18, 0.0, 1.0)
    cov_r = 0.28 + 0.07 * scallop + 0.03 * barb
    cov_g = 0.19 + 0.05 * scallop + 0.02 * barb
    cov_b = 0.13 + 0.04 * scallop + 0.02 * barb
    rem_r = (0.33 + 0.07 * bars + 0.03 * barb) * (0.90 + 0.10 * shafts)
    rem_g = (0.24 + 0.05 * bars + 0.02 * barb) * (0.90 + 0.10 * shafts)
    rem_b = (0.16 + 0.04 * bars + 0.02 * barb) * (0.90 + 0.10 * shafts)
    mid_r = rem_r * (1.0 - covert_t) + cov_r * covert_t
    mid_g = rem_g * (1.0 - covert_t) + cov_g * covert_t
    mid_b = rem_b * (1.0 - covert_t) + cov_b * covert_t
    tip_r = 0.11 + 0.03 * barb
    tip_g = 0.09 + 0.03 * barb
    tip_b = 0.08 + 0.02 * barb
    r[m2] = (mid_r * (1.0 - tip_t) + tip_r * tip_t)[m2]
    g[m2] = (mid_g * (1.0 - tip_t) + tip_g * tip_t)[m2]
    b[m2] = (mid_b * (1.0 - tip_t) + tip_b * tip_t)[m2]

    # Region 3 [0.68..0.84]: Broad rufous red-tailed hawk tail with dark subterminal band & pale terminal rim
    m3 = (u >= 0.68) & (u < 0.84)
    band = np.exp(-((v - 0.85) / 0.048) ** 2)
    rim = np.clip((v - 0.93) / 0.04, 0.0, 1.0)
    tail_r = (0.64 + 0.06 * barb) * (1.0 - 0.76 * band) * (1.0 - 0.25 * rim) + 0.78 * 0.25 * rim
    tail_g = (0.26 + 0.04 * barb) * (1.0 - 0.76 * band) * (1.0 - 0.25 * rim) + 0.68 * 0.25 * rim
    tail_b = (0.13 + 0.03 * barb) * (1.0 - 0.76 * band) * (1.0 - 0.25 * rim) + 0.56 * 0.25 * rim
    r[m3], g[m3], b[m3] = tail_r[m3], tail_g[m3], tail_b[m3]

    # Region 4 [0.84..1.00]: Glossy dark eyes (v < 0.42), yellow scaly tarsi & dark talon tips (v >= 0.42)
    m4 = u >= 0.84
    yel_t = np.clip((v - 0.44) / 0.06, 0.0, 1.0)
    talon_t = np.clip((v - 0.90) / 0.05, 0.0, 1.0)
    lr = (0.85 + 0.04 * barb) * (1.0 - talon_t) + 0.10 * talon_t
    lg = (0.68 + 0.04 * barb) * (1.0 - talon_t) + 0.09 * talon_t
    lb = (0.17 + 0.03 * barb) * (1.0 - talon_t) + 0.09 * talon_t
    r[m4] = (0.08 * (1.0 - yel_t) + lr * yel_t)[m4]
    g[m4] = (0.07 * (1.0 - yel_t) + lg * yel_t)[m4]
    b[m4] = (0.07 * (1.0 - yel_t) + lb * yel_t)[m4]

    rgba = np.zeros((size, size, 4), dtype=np.uint8)
    rgba[..., 0] = np.clip(r * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 1] = np.clip(g * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 2] = np.clip(b * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 3] = 255
    albedo_path = out_dir / "bird_plumage.png"
    write_png_rgba(albedo_path, rgba)

    height = 0.6 * barb + 0.4 * scallop
    dh_dx = np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)
    dh_dy = np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)
    nx = -dh_dx * 0.60
    ny = -dh_dy * 0.60
    nz = np.ones_like(nx)
    inv_len = 1.0 / np.sqrt(nx * nx + ny * ny + nz * nz)
    n_rgba = np.zeros((size, size, 4), dtype=np.uint8)
    n_rgba[..., 0] = np.clip((nx * inv_len * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    n_rgba[..., 1] = np.clip((ny * inv_len * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    n_rgba[..., 2] = np.clip((nz * inv_len * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    n_rgba[..., 3] = 255
    normal_path = out_dir / "bird_plumage_normal.linear.png"
    write_png_rgba(normal_path, n_rgba)
    return albedo_path, normal_path


def bird_skeleton():
    """23-joint parent-first Y-up woodland hawk skeleton with vertically-folding wings and fanned tail."""
    joints = []

    def add(name, parent, offset):
        idx = len(joints)
        joints.append({"name": name, "parent": parent, "rest": [list(offset), list(IDENT_Q), list(ONE_S)]})
        return idx

    add("root", None, (0.0, 0.24, 0.0))             # 0
    add("spine", 0, (0.0, 0.0, 0.0))                # 1
    add("chest", 1, (0.08, 0.02, 0.0))              # 2
    add("neck", 2, (0.09, 0.04, 0.0))               # 3
    add("head", 3, (0.06, 0.04, 0.0))               # 4
    add("beak_lower", 4, (0.045, -0.014, 0.0))      # 5
    add("tail_base", 1, (-0.16, -0.01, 0.0))        # 6
    add("tail_fan_l", 6, (-0.02, 0.0, -0.022))      # 7
    add("tail_fan_r", 6, (-0.02, 0.0, 0.022))       # 8

    # Left wing (-Z) and Right wing (+Z): 4 joints each
    for tag, s in (("l", -1.0), ("r", 1.0)):
        sh = add(f"wing_{tag}_shoulder", 2, (-0.01, 0.025, s * 0.065))  # 9 / 13
        el = add(f"wing_{tag}_elbow", sh, (-0.01, 0.0, s * 0.155))      # 10 / 14
        wr = add(f"wing_{tag}_wrist", el, (0.025, 0.0, s * 0.175))      # 11 / 15
        add(f"wing_{tag}_primaries", wr, (-0.015, 0.0, s * 0.125))      # 12 / 16

    # Left and Right legs (resting talons at y = 0.0)
    for tag, s in (("l", -1.0), ("r", 1.0)):
        th = add(f"leg_{tag}_thigh", 1, (-0.02, -0.05, s * 0.044))      # 17 / 20
        sn = add(f"leg_{tag}_shin", th, (0.01, -0.09, 0.0))             # 18 / 21
        add(f"leg_{tag}_foot", sn, (0.01, -0.10, 0.0))                  # 19 / 22

    assert len(joints) == 23
    return joints


def _add_feather_blade(bm, uv, root_xyz, tip_xyz, width_root, width_mid, width_tip, thickness, up_vec, u_range, v_range):
    """Build a sculpted 3D cambered feather blade between root and tip."""
    p0 = Vector(root_xyz)
    p1 = Vector(tip_xyz)
    axis = p1 - p0
    length = axis.length
    if length < 1e-5:
        return
    fwd = axis / length
    up = Vector(up_vec).normalized()
    side = fwd.cross(up)
    if side.length < 1e-5:
        side = fwd.cross(Vector((1, 0, 0)))
    side.normalize()
    up = side.cross(fwd).normalized()

    stations = [
        (0.00, width_root, thickness * 1.1, 0.000),
        (0.25, width_mid, thickness, 0.004),
        (0.60, width_mid * 0.94, thickness * 0.75, 0.005),
        (0.86, width_tip, thickness * 0.45, 0.002),
        (1.00, width_tip * 0.30, thickness * 0.2, 0.000),
    ]
    rings = []
    for frac, w, th, camber in stations:
        c = p0 + axis * frac + up * camber
        ring = []
        for j in range(6):
            a = 2.0 * math.pi * j / 6
            pt = c + side * (w * 0.5 * math.cos(a)) + up * (th * 0.5 * math.sin(a))
            ring.append((pt.x, pt.y, pt.z))
        rings.append(ring)
    add_loft_to_bm(bm, rings, uv, u_range, v_range, cap_start=True, cap_end=True)


def build_bird_geometry(joints):
    """Construct voxel-remeshed hawk body, solid cambered airfoil wings, overlapping fanned tail, and legs."""
    parts = []

    # 1. Unified Voxel-Remeshed Organic Raptor Body + Neck + Hooded Head + Hooked Beak + Feathered Thighs
    def make_body(bm, uv):
        profile = [
            (-0.20, 0.225, 0.022, 0.020, 0.030),  # tail base
            (-0.13, 0.228, 0.048, 0.052, 0.056),  # rump
            (-0.02, 0.236, 0.068, 0.084, 0.074),  # deep keeled breast
            (0.08, 0.252, 0.072, 0.086, 0.076),   # broad raptor chest
            (0.16, 0.278, 0.054, 0.060, 0.056),   # neck base
            (0.21, 0.308, 0.044, 0.044, 0.044),   # neck
            (0.255, 0.330, 0.044, 0.042, 0.043),  # cranium
            (0.292, 0.326, 0.028, 0.024, 0.028),  # forehead / cere
        ]
        rings = []
        for x, cy, rt, rb, rz in profile:
            ring = []
            for j in range(14):
                a = 2.0 * math.pi * j / 14
                ry = rt if math.sin(a) >= 0.0 else rb
                ring.append((x, cy + ry * math.sin(a), rz * math.cos(a)))
            rings.append(ring)
        add_loft_to_bm(bm, rings, uv, (0.0, 1.0), (0.0, 1.0), cap_start=True, cap_end=True)

        # Fierce supraorbital raptor brow ridges
        for s in (-1.0, 1.0):
            add_ellipsoid_to_bm(bm, (0.272, 0.352, s * 0.029), (0.026, 0.011, 0.014), rot_z=-0.12)
            # Feathered upper thighs (crus) smoothly fused into lower flank
            add_ellipsoid_to_bm(bm, (-0.018, 0.175, s * 0.044), (0.036, 0.050, 0.030), rot_z=0.10)

        # Integrated curved hooked raptor upper beak
        beak_profile = [
            (0.282, 0.325, 0.018, 0.014, 0.018),
            (0.306, 0.324, 0.015, 0.010, 0.014),
            (0.326, 0.317, 0.010, 0.007, 0.009),
            (0.339, 0.303, 0.006, 0.005, 0.005),
            (0.343, 0.291, 0.003, 0.003, 0.003),
        ]
        brings = [
            [(x, cy + (rt if math.sin(2 * math.pi * j / 8) >= 0 else rb) * math.sin(2 * math.pi * j / 8), rz * math.cos(2 * math.pi * j / 8)) for j in range(8)]
            for x, cy, rt, rb, rz in beak_profile
        ]
        add_loft_to_bm(bm, brings, uv, (0.0, 1.0), (0.0, 1.0), cap_start=True, cap_end=True)

    def w_body_raw(pos):
        x, y, z = pos
        az = abs(z)
        if x < 0.04:
            t = smoothstep((x - (-0.04)) / 0.10)
            w_core = [(1, 1.0 - t), (2, t)]
        elif x < 0.17:
            t = smoothstep((x - 0.12) / 0.07)
            w_core = [(2, 1.0 - t), (3, t)]
        elif x < 0.23:
            t = smoothstep((x - 0.18) / 0.06)
            w_core = [(3, 1.0 - t), (4, t)]
        else:
            w_core = [(4, 1.0)]

        # Smooth continuous feathered-thigh blend (eliminates hard groin box cutoff & flight-tuck stretch!)
        m_thigh = (
            smoothstep((0.215 - y) / 0.065)
            * smoothstep((az - 0.012) / 0.028)
            * smoothstep((x - (-0.090)) / 0.045)
            * smoothstep((0.060 - x) / 0.045)
        )
        m_core = max(0.0, 1.0 - m_thigh)
        acc = {}
        for ji, w in w_core:
            acc[ji] = acc.get(ji, 0.0) + m_core * w
        if m_thigh > 1e-5:
            th = 17 if z < 0.0 else 20
            acc[th] = acc.get(th, 0.0) + m_thigh
        return list(acc.items())

    body_obj = build_remeshed_object(
        "bird_body",
        make_body,
        _hawk_body_uv,
        voxel_size=0.0058,
        smooth_iters=4,
        smooth_factor=0.45,
        decimate_ratio=0.38,
    )
    w_body = smooth_part_weights(body_obj, w_body_raw, iterations=18, blend=0.60)
    parts.append((body_obj, w_body))

    # 2. Recessed Dark Glossy Raptor Eyes (joint 4)
    def make_eyes(bm, uv):
        for s in (-1.0, 1.0):
            ret = bmesh.ops.create_uvsphere(bm, u_segments=8, v_segments=6, radius=0.009)
            for v in ret["verts"]:
                v.co.x += 0.276
                v.co.y += 0.338
                v.co.z += s * 0.032
            for f in bm.faces:
                if all(v in ret["verts"] for v in f.verts):
                    f.smooth = True
                    for lp in f.loops:
                        lp[uv].uv = (0.89, 0.20)

    parts.append((build_part_object("bird_eyes", make_eyes, subsurf_levels=0), lambda _p: [(4, 1.0)]))

    # 3. Broad Overlapping Fanned Rufous Tail (9 wide overlapping rectrices — ZERO gaps!)
    def make_tail(bm, uv):
        for k in range(-4, 5):
            ang = k * 0.068
            rx = -0.155
            ry = 0.228 + 0.002 * (4 - abs(k))
            rz = k * 0.0085
            tx = rx - 0.260 * math.cos(ang)
            ty = ry - 0.010
            tz = rz + 0.260 * math.sin(ang)
            _add_feather_blade(
                bm, uv, (rx, ry, rz), (tx, ty, tz),
                0.036, 0.056, 0.048, 0.006, (0, 1, 0),
                (0.70, 0.82), (0.04, 0.97),
            )

    def w_tail(pos):
        _, _, z = pos
        if abs(z) < 0.018:
            return [(6, 1.0)]
        t = smoothstep((abs(z) - 0.018) / 0.034)
        return [(6, 1.0 - t), (7 if z < 0 else 8, t)]

    parts.append((build_part_object("bird_tail", make_tail, subsurf_levels=1), w_tail))

    # 4. Solid, Broad, Cambered Raptor Wings (full-chord continuous secondary apron + 6 slotted outer primaries)
    for tag, s, j_sh, j_el, j_wr, j_pr in (("l", -1.0, 9, 10, 11, 12), ("r", 1.0, 13, 14, 15, 16)):
        def make_wing(bm, uv, side=s):
            # A. Full-chord cambered airfoil covering BOTH coverts AND solid secondary flight web (ZERO comb gaps!)
            # (z_mag, x_lead, x_trail, y_mid, thickness, camber)
            stations = [
                (0.045, 0.138, -0.185, 0.282, 0.036, 0.013),
                (0.115, 0.148, -0.205, 0.285, 0.032, 0.015),
                (0.195, 0.152, -0.212, 0.287, 0.027, 0.015),
                (0.275, 0.154, -0.208, 0.287, 0.023, 0.014),
                (0.355, 0.150, -0.195, 0.286, 0.019, 0.012),
                (0.425, 0.136, -0.162, 0.285, 0.015, 0.009),
                (0.485, 0.105, -0.112, 0.284, 0.011, 0.006),
                (0.525, 0.072, -0.055, 0.283, 0.008, 0.004),
            ]
            rings = []
            for idx_s, (zm, xl, xt, ym, th, camb) in enumerate(stations):
                z = side * zm
                ring = []
                # Gentle scalloped secondary trailing edge relief
                scallop_x = 0.006 * math.sin(idx_s * 2.1)
                for j in range(14):
                    a = 2.0 * math.pi * j / 14
                    chord_t = 0.5 * (1.0 - math.cos(a))  # 0 at leading edge, 1 at trailing edge
                    x = lerp(xl, xt + scallop_x, chord_t)
                    thick_env = math.sin(math.pi * (chord_t ** 0.62))
                    y = ym + camb * math.sin(math.pi * chord_t) + 0.5 * th * thick_env * math.sin(a)
                    ring.append((x, y, z))
                rings.append(ring)
            # Map u along span [0.36..0.64], v along chord [0.04..0.82]
            n_rings, n_sides = len(rings), len(rings[0])
            vrings = [[bm.verts.new(Vector(p)) for p in r] for r in rings]
            for k in range(n_rings - 1):
                u0 = lerp(0.36, 0.63, k / (n_rings - 1))
                u1 = lerp(0.36, 0.63, (k + 1) / (n_rings - 1))
                for j in range(n_sides):
                    jn = (j + 1) % n_sides
                    ct0 = 0.5 * (1.0 - math.cos(2.0 * math.pi * j / n_sides))
                    ct1 = 0.5 * (1.0 - math.cos(2.0 * math.pi * jn / n_sides))
                    v0 = lerp(0.05, 0.80, ct0)
                    v1 = lerp(0.05, 0.80, ct1)
                    quad = (vrings[k][j], vrings[k + 1][j], vrings[k + 1][jn], vrings[k][jn]) if side < 0 else (vrings[k][j], vrings[k][jn], vrings[k + 1][jn], vrings[k + 1][j])
                    uvs = ((u0, v0), (u1, v0), (u1, v1), (u0, v1)) if side < 0 else ((u0, v0), (u0, v1), (u1, v1), (u1, v0))
                    f = bm.faces.new(quad)
                    f.smooth = True
                    for lp, uvc in zip(f.loops, uvs):
                        lp[uv].uv = uvc
            # Cap root and tip cleanly
            for end_idx, flip_c in ((0, side > 0), (n_rings - 1, side < 0)):
                c = sum((Vector(p) for p in rings[end_idx]), Vector((0, 0, 0))) / n_sides
                vc = bm.verts.new(c)
                for j in range(n_sides):
                    jn = (j + 1) % n_sides
                    tri = (vc, vrings[end_idx][j], vrings[end_idx][jn]) if flip_c else (vc, vrings[end_idx][jn], vrings[end_idx][j])
                    f = bm.faces.new(tri)
                    f.smooth = True
                    for lp in f.loops:
                        lp[uv].uv = (0.48, 0.30)

            # B. 6 Broad Overlapping Primary Flight Feathers (solid overlapping inner base, slotted outer tips!)
            primary_specs = [
                # (root_x, root_z_mag, tip_x, tip_z_mag, tip_y_lift)
                (0.090, 0.440, 0.118, 0.618, 0.024),
                (0.058, 0.452, 0.068, 0.642, 0.020),
                (0.024, 0.455, 0.010, 0.638, 0.014),
                (-0.010, 0.448, -0.050, 0.616, 0.008),
                (-0.044, 0.435, -0.106, 0.578, 0.002),
                (-0.078, 0.415, -0.158, 0.530, -0.004),
            ]
            for rx, rzm, tx, tzm, tyl in primary_specs:
                _add_feather_blade(
                    bm, uv,
                    (rx, 0.283, side * rzm),
                    (tx, 0.283 + tyl, side * tzm),
                    0.042, 0.046, 0.018, 0.006, (0, 1, 0),
                    (0.56, 0.66), (0.48, 0.98),
                )

        def w_wing(pos, sh=j_sh, el=j_el, wr=j_wr, pr=j_pr):
            zm = abs(pos[2])
            if zm < 0.18:
                t = smoothstep((zm - 0.065) / 0.115)
                return [(2, (1.0 - t) * 0.20), (sh, 0.80 + 0.20 * t)]
            if zm < 0.36:
                t = smoothstep((zm - 0.18) / 0.10)
                return [(sh, 1.0 - t), (el, t)]
            if zm < 0.47:
                t = smoothstep((zm - 0.36) / 0.08)
                return [(el, 1.0 - t), (wr, t)]
            t = smoothstep((zm - 0.47) / 0.07)
            return [(wr, 1.0 - t), (pr, t)]

        parts.append((build_part_object(f"bird_wing_{tag}", make_wing, subsurf_levels=1), w_wing))

    # 5. Slender Yellow Tarsi + Curved Grasping Talons (resting on y = 0.0)
    for tag, s, j_th, j_sn, j_ft in (("l", -1.0, 17, 18, 19), ("r", 1.0, 20, 21, 22)):
        def make_leg(bm, uv, side=s):
            z0 = side * 0.044
            stations = [
                (0.145, -0.014, 0.015, 0.014),
                (0.100, -0.010, 0.010, 0.010),
                (0.050, -0.005, 0.0085, 0.0085),
                (0.012, 0.000, 0.0095, 0.0095),
            ]
            rings = [[(dx + rx * math.cos(2 * math.pi * j / 8), y, z0 + rz * math.sin(2 * math.pi * j / 8)) for j in range(8)] for y, dx, rx, rz in stations]
            add_loft_to_bm(bm, rings, uv, (0.86, 0.96), (0.55, 0.84), cap_start=True, cap_end=True, flip=True)
            for ang, length in ((-0.38, 0.050), (0.0, 0.060), (0.38, 0.048), (math.pi, 0.040)):
                tx = math.cos(ang) * length
                tz = z0 + math.sin(ang) * length
                _add_feather_blade(bm, uv, (0.0, 0.010, z0), (tx, 0.004, tz), 0.010, 0.008, 0.004, 0.008, (0, 1, 0), (0.86, 0.96), (0.62, 0.97))

        def w_leg(pos, th=j_th, sn=j_sn, ft=j_ft):
            _, y, _ = pos
            if y > 0.115:
                return [(th, 1.0)]
            if y > 0.03:
                t = smoothstep((0.115 - y) / 0.045)
                return [(th, 1.0 - t), (sn, t)]
            return [(ft, 1.0)]

        parts.append((build_part_object(f"bird_leg_{tag}", make_leg, subsurf_levels=0), w_leg))

    return parts


def _folded_shoulder_quat(s):
    """Exact chest-space shoulder quaternion laying the folded wing flush along the sloping back and flank."""
    def norm(v):
        n = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
        return (v[0] / n, v[1] / n, v[2] / n)

    def cross(a, b):
        return (
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        )

    # Wingspan (s*Z) runs backward along the sloping chest/rump toward the tail base, converging gently inward
    span_dir = norm((-0.985, 0.005, -s * 0.165))
    z_dir = span_dir if s > 0.0 else (-span_dir[0], -span_dir[1], -span_dir[2])
    # Dorsal surface (+Y) faces outward along the flank and curves upward over the dorsal back
    y_hint = (0.0, 0.36, s * 0.93)
    x_dir = norm(cross(y_hint, z_dir))
    y_dir = norm(cross(z_dir, x_dir))

    m00, m01, m02 = x_dir[0], y_dir[0], z_dir[0]
    m10, m11, m12 = x_dir[1], y_dir[1], z_dir[1]
    m20, m21, m22 = x_dir[2], y_dir[2], z_dir[2]
    tr = m00 + m11 + m22
    if tr > 0.0:
        k = math.sqrt(tr + 1.0) * 2.0
        return ((m21 - m12) / k, (m02 - m20) / k, (m10 - m01) / k, 0.25 * k)
    if m00 > m11 and m00 > m22:
        k = math.sqrt(1.0 + m00 - m11 - m22) * 2.0
        return (0.25 * k, (m01 + m10) / k, (m02 + m20) / k, (m21 - m12) / k)
    if m11 > m22:
        k = math.sqrt(1.0 + m11 - m00 - m22) * 2.0
        return ((m01 + m10) / k, 0.25 * k, (m12 + m21) / k, (m02 - m20) / k)
    k = math.sqrt(1.0 + m22 - m00 - m11) * 2.0
    return ((m02 + m20) / k, (m12 + m21) / k, 0.25 * k, (m10 - m01) / k)


_FOLDED_SH_Q = {-1.0: _folded_shoulder_quat(-1.0), 1.0: _folded_shoulder_quat(1.0)}


def _bird_pose(
    joints,
    root_y=0.24,
    root_pitch=0.0,
    root_roll=0.0,
    chest_pitch=0.0,
    neck_pitch=0.0,
    neck_yaw=0.0,
    head_pitch=0.0,
    head_yaw=0.0,
    beak_open=0.0,
    tail_pitch=0.0,
    tail_spread=0.0,
    sh_flap=0.0,
    sh_sweep=0.0,
    sh_twist=0.0,
    el_fold_y=0.0,
    el_flap_x=0.0,
    wr_fold_y=0.0,
    wr_flap_x=0.0,
    pr_fan_y=0.0,
    pr_lift_x=0.0,
    wing_fold_t=0.0,
    leg_tuck=0.0,
    leg_crouch=0.0,
):
    pose = [[list(j["rest"][0]), list(IDENT_Q), list(ONE_S)] for j in joints]
    pose[0] = [[0.0, root_y, 0.0], list(q_euler_zxy(rz=root_pitch, rx=root_roll, ry=0.0)), list(ONE_S)]
    pose[2][1] = list(q_euler_zxy(rz=chest_pitch))
    pose[3][1] = list(q_euler_zxy(rz=neck_pitch, ry=neck_yaw))
    pose[4][1] = list(q_euler_zxy(rz=head_pitch, ry=head_yaw))
    pose[5][1] = list(q_axis("z", -beak_open))
    pose[6][1] = list(q_euler_zxy(rz=tail_pitch))
    pose[7][1] = list(q_axis("y", tail_spread))
    pose[8][1] = list(q_axis("y", -tail_spread))

    # Left (-1) and Right (+1) wings:
    # When wing_fold_t -> 1.0 (perched), wings slerp smoothly into a flush dorsal/flank cape
    # telescoping smoothly along the sloping back and converging to sleek closed primary tips
    # right over the dark rump and tail base (zero upward wing walls, zero downward spikes!).
    sh_sx = lerp(1.0, 0.28, wing_fold_t)
    sh_sz = lerp(1.0, 0.64, wing_fold_t)
    wr_sx = lerp(1.0, 0.84, wing_fold_t)
    wr_sz = lerp(1.0, 0.88, wing_fold_t)
    pr_sx = lerp(1.0, 0.62, wing_fold_t)
    pr_sz = lerp(1.0, 0.76, wing_fold_t)
    for s, j_sh, j_el, j_wr, j_pr in ((-1.0, 9, 10, 11, 12), (1.0, 13, 14, 15, 16)):
        q_flight_sh = q_euler_zxy(rz=sh_twist, rx=s * sh_flap, ry=s * sh_sweep)
        pose[j_sh][0] = [
            -0.01,
            lerp(0.025, 0.014, wing_fold_t),
            s * lerp(0.065, 0.074, wing_fold_t),
        ]
        pose[j_sh][1] = list(q_slerp(q_flight_sh, _FOLDED_SH_Q[s], wing_fold_t))
        pose[j_sh][2] = [sh_sx, 1.0, sh_sz]
        pose[j_el][1] = list(q_euler_zxy(rz=0.0, rx=s * el_flap_x, ry=s * el_fold_y))
        pose[j_wr][1] = list(q_euler_zxy(rz=0.0, rx=s * wr_flap_x, ry=s * wr_fold_y))
        pose[j_wr][2] = [wr_sx, 1.0, wr_sz]
        pose[j_pr][1] = list(q_euler_zxy(rz=0.0, rx=s * pr_lift_x, ry=s * pr_fan_y))
        pose[j_pr][2] = [pr_sx, 1.0, pr_sz]

    # Tuck yellow tarsi and talons flush against undertail plumage in flight!
    th_p = lerp(-root_pitch + 0.55 * leg_crouch, -1.62, leg_tuck)
    sn_p = lerp(-1.05 * leg_crouch, -0.10, leg_tuck)
    ft_p = lerp(0.50 * leg_crouch, -0.20, leg_tuck)
    for j_th, j_sn, j_ft in ((17, 18, 19), (20, 21, 22)):
        pose[j_th][1] = list(q_axis("z", th_p))
        pose[j_sn][1] = list(q_axis("z", sn_p))
        pose[j_ft][1] = list(q_axis("z", ft_p))

    return pose


# Sleek perched dorsal/flank wing fold driven by _FOLDED_SH_Q + wing_fold_t=1.0:
# wings lie smoothly along the sloping back and flanks, converging over the rump and tail base!
FOLDED_WING = dict(
    sh_flap=0.0,
    sh_sweep=0.0,
    sh_twist=0.0,
    el_fold_y=0.0,
    el_flap_x=0.0,
    wr_fold_y=0.0,
    wr_flap_x=0.0,
    pr_fan_y=0.0,
    pr_lift_x=0.0,
    wing_fold_t=1.0,
)


def _flap_params(ph):
    ang = 2.0 * math.pi * ph
    flap = -0.10 - 0.66 * math.cos(ang)
    up_t = max(0.0, -math.sin(ang))
    down_t = max(0.0, math.sin(ang))
    return dict(
        root_y=0.24 - 0.045 * math.cos(ang - 0.5),
        root_pitch=0.05 + 0.08 * math.sin(ang),
        root_roll=0.0,
        neck_pitch=-0.06 - 0.04 * math.sin(ang),
        head_pitch=0.04,
        head_yaw=0.0,
        tail_pitch=-0.06 - 0.06 * down_t,
        tail_spread=0.24 + 0.14 * down_t,
        sh_flap=flap,
        sh_sweep=0.14 * down_t - 0.16 * up_t,
        sh_twist=0.18 * down_t - 0.14 * up_t,
        el_fold_y=0.30 * up_t,
        el_flap_x=0.22 * math.sin(ang - 0.4),
        wr_fold_y=-0.40 * up_t,
        wr_flap_x=0.32 * math.sin(ang - 0.8),
        pr_fan_y=0.10 * down_t - 0.12 * up_t,
        pr_lift_x=-0.18 * down_t + 0.24 * up_t,
        leg_tuck=1.0,
        leg_crouch=0.0,
    )


def _glide_params(t):
    ph = 2.0 * math.pi * (t / GLIDE_DUR)
    return dict(
        root_y=0.24 + 0.015 * math.sin(ph),
        root_pitch=-0.03 + 0.02 * math.sin(ph),
        root_roll=0.08 * math.sin(ph),
        neck_pitch=-0.04,
        head_pitch=0.05,
        head_yaw=0.10 * math.sin(ph),
        tail_pitch=-0.04,
        tail_spread=0.34 + 0.04 * math.sin(ph),
        sh_flap=-0.10 + 0.03 * math.sin(ph),
        sh_sweep=-0.08,
        sh_twist=0.04,
        el_fold_y=0.04,
        el_flap_x=0.04,
        wr_fold_y=-0.10,
        wr_flap_x=-0.06,
        pr_fan_y=0.08,
        pr_lift_x=-0.16,
        leg_tuck=1.0,
        leg_crouch=0.0,
    )


def sample_bird_flap(joints, t):
    """Rhythmic woodland raptor wingbeat: extended primary-splayed downstroke + wrist-folded upstroke."""
    return _bird_pose(joints, **_flap_params((t / FLAP_DUR) % 1.0))


def sample_bird_glide(joints, t):
    """Soaring glide: cambered extended wings, slight dihedral, splayed primaries, fanned tail, subtle bank."""
    return _bird_pose(joints, **_glide_params(t))


def sample_bird_takeoff(joints, t):
    """Perched folded wings -> crouch -> unfold -> launch wingbeats matching flap entry."""
    if t <= 0.45:
        look = math.sin(2.0 * math.pi * t / 0.9)
        return _bird_pose(
            joints,
            root_y=0.24,
            root_pitch=0.46,
            neck_pitch=-0.30,
            head_pitch=-0.14,
            head_yaw=0.22 * look,
            tail_pitch=-0.26,
            tail_spread=-0.08,
            leg_tuck=0.0,
            leg_crouch=0.0,
            **FOLDED_WING,
        )
    if t <= 0.90:
        u = smootherstep((t - 0.45) / 0.45)
        crouch = math.sin(math.pi * u)
        return _bird_pose(
            joints,
            root_y=lerp(0.24, 0.21, crouch),
            root_pitch=lerp(0.46, 0.22, u),
            neck_pitch=lerp(-0.30, -0.10, u),
            head_pitch=lerp(-0.14, 0.04, u),
            tail_pitch=lerp(-0.26, -0.12, u),
            tail_spread=lerp(-0.08, 0.34, u),
            sh_flap=-0.76,
            sh_sweep=0.12,
            sh_twist=0.08,
            el_fold_y=0.0,
            el_flap_x=lerp(0.0, -0.10, u),
            wr_fold_y=0.0,
            wr_flap_x=lerp(0.0, -0.12, u),
            pr_fan_y=lerp(0.0, 0.10, u),
            pr_lift_x=lerp(0.0, -0.12, u),
            wing_fold_t=lerp(1.0, 0.0, u),
            leg_tuck=0.0,
            leg_crouch=0.85 * crouch,
        )
    u = (t - 0.90) / 0.90
    ang = 2.0 * math.pi * u
    tuck = smootherstep(min(1.0, u / 0.55))
    flap = -0.10 - 0.66 * math.cos(ang)
    up_t = max(0.0, -math.sin(ang))
    down_t = max(0.0, math.sin(ang))
    return _bird_pose(
        joints,
        root_y=0.24 - 0.045 * math.cos(ang - 0.5),
        root_pitch=lerp(0.22, 0.05, u) + 0.08 * math.sin(ang),
        neck_pitch=-0.06 - 0.04 * math.sin(ang),
        head_pitch=0.04,
        tail_pitch=-0.08 - 0.06 * down_t,
        tail_spread=lerp(0.34, 0.24, u) + 0.14 * down_t,
        sh_flap=flap,
        sh_sweep=0.14 * down_t - 0.16 * up_t,
        sh_twist=0.18 * down_t - 0.14 * up_t,
        el_fold_y=0.30 * up_t,
        el_flap_x=0.22 * math.sin(ang - 0.4),
        wr_fold_y=-0.40 * up_t,
        wr_flap_x=0.32 * math.sin(ang - 0.8),
        pr_fan_y=0.10 * down_t - 0.12 * up_t,
        pr_lift_x=-0.18 * down_t + 0.24 * up_t,
        leg_tuck=tuck,
        leg_crouch=0.0,
    )


def sample_bird_audition(joints, t):
    """Continuous 8.6 s audition choreography: perched takeoff -> 4 flaps -> smooth level-out -> soaring glide."""
    if t < TAKEOFF_DUR:
        return sample_bird_takeoff(joints, t)
    # 4 full flap cycles: 1.80..4.60 s (4 * 0.70 = 2.80 s)
    flap_end = TAKEOFF_DUR + 4.0 * FLAP_DUR  # 4.60 s
    if t < flap_end:
        return sample_bird_flap(joints, t - TAKEOFF_DUR)
    # Smooth 0.50 s level-out transition from flap into soaring glide (4.60..5.10 s — ZERO 39 deg snap!)
    blend_end = flap_end + 0.50  # 5.10 s
    if t < blend_end:
        u = smootherstep((t - flap_end) / 0.50)
        p_flap = _flap_params(((t - TAKEOFF_DUR) / FLAP_DUR) % 1.0)
        p_glide = _glide_params(t - flap_end)
        blended = {k: lerp(p_flap[k], p_glide[k], u) for k in p_flap}
        return _bird_pose(joints, **blended)
    return sample_bird_glide(joints, t - flap_end)


def _write_thanim(path: Path, joints, vertices, triangles, duration, poses):
    data = {
        "joints": joints,
        "vertices": vertices,
        "triangles": triangles,
        "convention": "in_place",
        "duration": round(float(duration), 6),
        "poses": [
            [[[round(x, 6) for x in tr], [round(x, 6) for x in rot], [round(x, 6) for x in sc]] for tr, rot, sc in frame]
            for frame in poses
        ],
    }
    path.write_text(json.dumps(data, separators=(",", ":")))


def build_bird(out_dir: Path):
    """Build complete woodland hawk master, textures, glTF, continuous audition clip, and standalone named clips."""
    reset_scene()
    out_dir.mkdir(parents=True, exist_ok=True)
    albedo_path, normal_path = generate_bird_textures(out_dir)
    joints = bird_skeleton()
    parts = build_bird_geometry(joints)
    arm_obj = create_blender_armature("bird_armature", joints)
    vertices, triangles = extract_skinned_mesh(parts, joints)
    blend_path, gltf_path = attach_material_and_export(
        "bird", parts, arm_obj, albedo_path, normal_path, out_dir, joints=joints
    )

    # Standalone looping clips: EXACT N = round(dur * 60) frames with NO duplicate closing frame!
    def sample_clip(fn, dur, loop):
        n = int(round(dur * KEY_RATE))
        frames = [fn(joints, i / KEY_RATE) for i in range(n)]
        if not loop:
            frames.append(fn(joints, dur))
        return frames

    takeoff_poses = sample_clip(sample_bird_takeoff, TAKEOFF_DUR, loop=False)    # 109 frames
    flap_poses = sample_clip(sample_bird_flap, FLAP_DUR, loop=True)              # 42 frames (exact 60 Hz!)
    glide_poses = sample_clip(sample_bird_glide, GLIDE_DUR, loop=True)           # 120 frames (exact 60 Hz!)
    audition_poses = sample_clip(sample_bird_audition, AUDITION_DUR, loop=True)  # 516 frames

    _write_thanim(out_dir / "bird_takeoff.thanim", joints, vertices, triangles, TAKEOFF_DUR, takeoff_poses)
    _write_thanim(out_dir / "bird_flap.thanim", joints, vertices, triangles, FLAP_DUR, flap_poses)
    _write_thanim(out_dir / "bird_glide.thanim", joints, vertices, triangles, GLIDE_DUR, glide_poses)
    _write_thanim(out_dir / "bird.thanim", joints, vertices, triangles, AUDITION_DUR, audition_poses)

    # Measure ACTUAL deformed skin vertex width (not just joint origins!) for perched, glide, and flap!
    w_rest = fk_world_positions(joints, [j["rest"] for j in joints])

    def deformed_wing_width(frame):
        w_cur = fk_world_positions(joints, frame)
        min_z, max_z = 999.0, -999.0
        for v in vertices:
            px, py, pz = v["position"]
            z_acc = 0.0
            for ji, wt in zip(v["joints"], v["weights"]):
                if wt <= 0.0:
                    continue
                rp, rr = w_rest[ji]
                cp, cr = w_cur[ji]
                loc = q_rot_vec((-rr[0], -rr[1], -rr[2], rr[3]), (px - rp[0], py - rp[1], pz - rp[2]))
                rl = q_rot_vec(cr, loc)
                z_acc += wt * (cp[2] + rl[2])
            if z_acc < min_z:
                min_z = z_acc
            if z_acc > max_z:
                max_z = z_acc
        return max_z - min_z

    folded_span = deformed_wing_width(takeoff_poses[0])
    glide_span = deformed_wing_width(glide_poses[0])
    flap_max_span = max(deformed_wing_width(f) for f in flap_poses[::4])

    return {
        "species": "Woodland red-tailed hawk",
        "joints": len(joints),
        "vertices": len(vertices),
        "triangles": len(triangles),
        "blend": blend_path.name,
        "gltf": gltf_path.name,
        "albedo": albedo_path.name,
        "normal": normal_path.name,
        "folded_deformed_width_m": round(folded_span, 4),
        "glide_wingspan_m": round(glide_span, 4),
        "flap_max_wingspan_m": round(flap_max_span, 4),
        "clips": {
            "takeoff": {"file": "bird_takeoff.thanim", "duration_s": TAKEOFF_DUR, "frames": len(takeoff_poses)},
            "flap": {"file": "bird_flap.thanim", "duration_s": FLAP_DUR, "frames": len(flap_poses)},
            "glide": {"file": "bird_glide.thanim", "duration_s": GLIDE_DUR, "frames": len(glide_poses)},
            "audition": {"file": "bird.thanim", "duration_s": AUDITION_DUR, "frames": len(audition_poses)},
        },
    }
