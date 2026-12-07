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
    add_loft_to_bm,
    attach_material_and_export,
    build_part_object,
    create_blender_armature,
    extract_skinned_mesh,
    fk_world_positions,
    lerp,
    q_axis,
    q_euler_zxy,
    q_rot_vec,
    reset_scene,
    smootherstep,
    smoothstep,
    write_png_rgba,
)

KEY_RATE = 60
TAKEOFF_DUR = 1.8
FLAP_DUR = 0.72
GLIDE_DUR = 2.0


def generate_bird_textures(out_dir: Path):
    """Generate deterministic 1024x1024 sRGB woodland hawk plumage and linear feather-barb normal map."""
    size = 1024
    y_idx, x_idx = np.mgrid[0:size, 0:size].astype(np.float32)
    u = x_idx / size
    v = y_idx / size  # wgpu/glTF top-left UV origin: v=0 top row, v=1 bottom row

    # Feather barb & scallop pattern
    barb = np.sin(u * 480.0 + v * 120.0) * 0.5 + 0.5
    scallop = np.sin(u * 65.0) * np.sin(v * 95.0) * 0.5 + 0.5
    streak = np.sin(u * 130.0 + np.sin(v * 25.0) * 1.2) * 0.5 + 0.5

    r = np.zeros((size, size), dtype=np.float32)
    g = np.zeros((size, size), dtype=np.float32)
    b = np.zeros((size, size), dtype=np.float32)

    # Region 1 [0.00..0.30]: Body (v<0.45 warm cream breast with dark streaks; v>=0.45 dark umber-brown mantle)
    m1 = u < 0.30
    back_t = np.clip((v - 0.42) / 0.16, 0.0, 1.0)
    belly_band = np.exp(-((v - 0.28) / 0.12) ** 2) * (streak > 0.62).astype(np.float32)
    breast_r = (0.88 - 0.46 * belly_band) + 0.04 * barb
    breast_g = (0.81 - 0.48 * belly_band) + 0.04 * barb
    breast_b = (0.68 - 0.44 * belly_band) + 0.03 * barb
    mantle_r = 0.29 + 0.09 * scallop + 0.04 * barb
    mantle_g = 0.20 + 0.07 * scallop + 0.03 * barb
    mantle_b = 0.14 + 0.05 * scallop + 0.02 * barb
    r[m1] = (breast_r * (1.0 - back_t) + mantle_r * back_t)[m1]
    g[m1] = (breast_g * (1.0 - back_t) + mantle_g * back_t)[m1]
    b[m1] = (breast_b * (1.0 - back_t) + mantle_b * back_t)[m1]

    # Region 2 [0.30..0.64]: Wings (warm brown coverts at low v -> barred tawny/dark primaries -> dark charcoal tips at high v)
    m2 = (u >= 0.30) & (u < 0.64)
    bars = (np.sin(v * 72.0) * 0.5 + 0.5)
    tip_t = np.clip((v - 0.72) / 0.20, 0.0, 1.0)
    mid_r = 0.34 + 0.14 * bars + 0.05 * barb
    mid_g = 0.24 + 0.11 * bars + 0.04 * barb
    mid_b = 0.16 + 0.08 * bars + 0.03 * barb
    tip_r = 0.12 + 0.04 * barb
    tip_g = 0.10 + 0.03 * barb
    tip_b = 0.09 + 0.03 * barb
    r[m2] = (mid_r * (1.0 - tip_t) + tip_r * tip_t)[m2]
    g[m2] = (mid_g * (1.0 - tip_t) + tip_g * tip_t)[m2]
    b[m2] = (mid_b * (1.0 - tip_t) + tip_b * tip_t)[m2]

    # Region 3 [0.64..0.82]: Rufous red-tailed hawk tail with dark subterminal band
    m3 = (u >= 0.64) & (u < 0.82)
    band = np.exp(-((v - 0.84) / 0.055) ** 2)
    tail_r = (0.64 + 0.06 * barb) * (1.0 - 0.75 * band)
    tail_g = (0.27 + 0.04 * barb) * (1.0 - 0.75 * band)
    tail_b = (0.14 + 0.03 * barb) * (1.0 - 0.75 * band)
    r[m3], g[m3], b[m3] = tail_r[m3], tail_g[m3], tail_b[m3]

    # Region 4 [0.82..1.00]: Beak (v<0.45 dark slate hooked beak), Yellow cere/legs (v>=0.45)
    m4 = u >= 0.82
    yel_t = np.clip((v - 0.46) / 0.06, 0.0, 1.0)
    r[m4] = (0.13 * (1.0 - yel_t) + (0.85 + 0.05 * barb) * yel_t)[m4]
    g[m4] = (0.12 * (1.0 - yel_t) + (0.68 + 0.04 * barb) * yel_t)[m4]
    b[m4] = (0.12 * (1.0 - yel_t) + (0.18 + 0.03 * barb) * yel_t)[m4]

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
    nx = -dh_dx * 0.65
    ny = -dh_dy * 0.65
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
    """23-joint parent-first Y-up woodland hawk skeleton with 4-bone Z-folding wings and fanned tail."""
    joints = []

    def add(name, parent, offset):
        idx = len(joints)
        joints.append({"name": name, "parent": parent, "rest": [list(offset), list(IDENT_Q), list(ONE_S)]})
        return idx

    # Rest pose: bird horizontal facing +X, wings extended along +-Z, talons at y = 0.0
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
        sh = add(f"wing_{tag}_shoulder", 2, (-0.01, 0.025, s * 0.068))  # 9 / 13
        el = add(f"wing_{tag}_elbow", sh, (-0.01, 0.0, s * 0.155))      # 10 / 14
        wr = add(f"wing_{tag}_wrist", el, (0.025, 0.0, s * 0.175))      # 11 / 15
        add(f"wing_{tag}_primaries", wr, (-0.015, 0.0, s * 0.125))      # 12 / 16

    # Left and Right legs (resting talons at y = 0.0)
    for tag, s in (("l", -1.0), ("r", 1.0)):
        th = add(f"leg_{tag}_thigh", 1, (-0.02, -0.05, s * 0.045))      # 17 / 20
        sn = add(f"leg_{tag}_shin", th, (0.01, -0.09, 0.0))             # 18 / 21
        add(f"leg_{tag}_foot", sn, (0.01, -0.10, 0.0))                  # 19 / 22

    assert len(joints) == 23
    return joints


def _add_feather_blade(bm, uv, root_xyz, tip_xyz, width_root, width_mid, width_tip, thickness, up_vec, u_range, v_range):
    """Build a sculpted 3D cambered feather blade (not a zero-thickness card) between root and tip."""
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
        (0.60, width_mid * 0.92, thickness * 0.75, 0.005),
        (0.88, width_tip, thickness * 0.45, 0.002),
        (1.00, width_tip * 0.25, thickness * 0.2, 0.000),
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
    """Construct sculpted, subdivided woodland hawk parts and assign smooth 4-bone weights."""
    parts = []

    # 1. Streamlined Avian Body + Neck + Head
    def make_body(bm, uv):
        # (x, cy, ry_top, ry_bot, rz)
        profile = [
            (-0.19, 0.225, 0.024, 0.022, 0.032),  # tail base
            (-0.12, 0.228, 0.048, 0.052, 0.058),  # rump
            (-0.02, 0.235, 0.068, 0.082, 0.078),  # mid body / deep keel
            (0.08, 0.250, 0.072, 0.086, 0.080),   # full chest
            (0.16, 0.275, 0.054, 0.062, 0.058),   # base of neck
            (0.21, 0.305, 0.044, 0.046, 0.046),   # neck
            (0.255, 0.328, 0.044, 0.042, 0.044),  # cranium
            (0.295, 0.326, 0.030, 0.026, 0.032),  # forehead / cere
        ]
        rings = []
        for x, cy, rt, rb, rz in profile:
            ring = []
            for j in range(14):
                a = 2.0 * math.pi * j / 14
                ry = rt if math.sin(a) >= 0.0 else rb
                ring.append((x, cy + ry * math.sin(a), rz * math.cos(a)))
            rings.append(ring)
        n_rings, n_sides = len(rings), len(rings[0])
        vrings = [[bm.verts.new(Vector(p)) for p in r] for r in rings]
        for k in range(n_rings - 1):
            u0 = lerp(0.02, 0.28, k / (n_rings - 1))
            u1 = lerp(0.02, 0.28, (k + 1) / (n_rings - 1))
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                a0 = 2.0 * math.pi * j / n_sides
                a1 = 2.0 * math.pi * jn / n_sides
                v0 = 0.45 + 0.45 * math.sin(a0)
                v1 = 0.45 + 0.45 * math.sin(a1)
                f = bm.faces.new((vrings[k][j], vrings[k][jn], vrings[k + 1][jn], vrings[k + 1][j]))
                f.smooth = True
                for loop, uvc in zip(f.loops, ((u0, v0), (u0, v1), (u1, v1), (u1, v0))):
                    loop[uv].uv = uvc
        for end_idx, flip in ((0, True), (n_rings - 1, False)):
            c = sum((Vector(p) for p in rings[end_idx]), Vector((0, 0, 0))) / n_sides
            vc = bm.verts.new(c)
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                tri = (vc, vrings[end_idx][j], vrings[end_idx][jn]) if flip else (vc, vrings[end_idx][jn], vrings[end_idx][j])
                f = bm.faces.new(tri)
                f.smooth = True
                for loop in f.loops:
                    loop[uv].uv = (0.15, 0.60)

        # Dark glossy raptor eyes
        for s in (-1.0, 1.0):
            ret = bmesh.ops.create_uvsphere(bm, u_segments=8, v_segments=6, radius=0.009)
            for v in ret["verts"]:
                v.co.x += 0.278
                v.co.y += 0.336
                v.co.z += s * 0.034
            for f in bm.faces:
                if all(v in ret["verts"] for v in f.verts):
                    f.smooth = True
                    for loop in f.loops:
                        loop[uv].uv = (0.88, 0.15)

    def w_body(pos):
        x, _, _ = pos
        if x < 0.04:
            t = smoothstep((x - (-0.04)) / 0.10)
            return [(1, 1.0 - t), (2, t)]
        if x < 0.17:
            t = smoothstep((x - 0.12) / 0.07)
            return [(2, 1.0 - t), (3, t)]
        if x < 0.23:
            t = smoothstep((x - 0.18) / 0.06)
            return [(3, 1.0 - t), (4, t)]
        return [(4, 1.0)]

    parts.append((build_part_object("bird_body", make_body, subsurf_levels=1), w_body))

    # 2. Hooked Raptor Upper Beak (joint 4) and Lower Beak (joint 5)
    def make_upper_beak(bm, uv):
        profile = [
            (0.285, 0.326, 0.017, 0.010, 0.017),
            (0.308, 0.325, 0.014, 0.008, 0.013),
            (0.328, 0.318, 0.010, 0.006, 0.009),
            (0.340, 0.303, 0.005, 0.004, 0.004),
            (0.343, 0.292, 0.002, 0.002, 0.002),
        ]
        rings = []
        for x, cy, rt, rb, rz in profile:
            rings.append([(x, cy + (rt if math.sin(2 * math.pi * j / 8) >= 0 else rb) * math.sin(2 * math.pi * j / 8), rz * math.cos(2 * math.pi * j / 8)) for j in range(8)])
        add_loft_to_bm(bm, rings, uv, (0.85, 0.96), (0.62, 0.12), cap_start=True, cap_end=True)

    parts.append((build_part_object("bird_upper_beak", make_upper_beak, subsurf_levels=1), lambda _p: [(4, 1.0)]))

    def make_lower_beak(bm, uv):
        profile = [
            (0.282, 0.315, 0.008, 0.009, 0.013),
            (0.305, 0.314, 0.006, 0.007, 0.010),
            (0.325, 0.312, 0.003, 0.004, 0.005),
        ]
        rings = [[(x, cy + rt * math.sin(2 * math.pi * j / 6), rz * math.cos(2 * math.pi * j / 6)) for j in range(6)] for x, cy, rt, rb, rz in profile]
        add_loft_to_bm(bm, rings, uv, (0.85, 0.94), (0.20, 0.10), cap_start=True, cap_end=True)

    parts.append((build_part_object("bird_lower_beak", make_lower_beak, subsurf_levels=1), lambda _p: [(5, 1.0)]))

    # 3. Articulated 7-Feather Fanned Tail (joints 6, 7, 8)
    def make_tail(bm, uv):
        # 7 overlapping rectrices fanned slightly at rest
        for k in range(-3, 4):
            ang = k * 0.085
            rx = -0.16
            ry = 0.230 + (0.003 if k % 2 == 0 else 0.0)
            rz = k * 0.011
            tx = rx - 0.255 * math.cos(ang)
            ty = ry - 0.012
            tz = rz + 0.255 * math.sin(ang)
            _add_feather_blade(bm, uv, (rx, ry, rz), (tx, ty, tz), 0.026, 0.044, 0.038, 0.007, (0, 1, 0), (0.66, 0.80), (0.05, 0.96))

    def w_tail(pos):
        _, _, z = pos
        if abs(z) < 0.018:
            return [(6, 1.0)]
        t = smoothstep((abs(z) - 0.018) / 0.032)
        return [(6, 1.0 - t), (7 if z < 0 else 8, t)]

    parts.append((build_part_object("bird_tail", make_tail, subsurf_levels=1), w_tail))

    # 4. Left & Right Sculpted Cambered Wings + Secondary Feathers + 6 Splayed Primary Flight Feathers
    for tag, s, j_sh, j_el, j_wr, j_pr in (("l", -1.0, 9, 10, 11, 12), ("r", 1.0, 13, 14, 15, 16)):
        def make_wing(bm, uv, side=s):
            # A. Cambered 3D airfoil main wing body from shoulder (z=0.06) to primary base (z=0.52)
            # (z_mag, x_lead, x_trail, y_mid, thickness, camber)
            stations = [
                (0.055, 0.135, -0.095, 0.282, 0.040, 0.012),
                (0.140, 0.145, -0.110, 0.286, 0.034, 0.014),
                (0.225, 0.148, -0.115, 0.287, 0.028, 0.014),
                (0.315, 0.152, -0.105, 0.287, 0.024, 0.012),
                (0.405, 0.145, -0.085, 0.286, 0.019, 0.010),
                (0.475, 0.118, -0.058, 0.285, 0.014, 0.007),
                (0.525, 0.082, -0.032, 0.284, 0.010, 0.004),
            ]
            rings = []
            for zm, xl, xt, ym, th, camb in stations:
                z = side * zm
                ring = []
                # Airfoil contour (12 points around chord)
                for j in range(12):
                    a = 2.0 * math.pi * j / 12
                    # cos(a) goes +1 (leading edge) to -1 (trailing edge)
                    chord_t = 0.5 * (1.0 - math.cos(a))  # 0 at leading edge, 1 at trailing edge
                    x = lerp(xl, xt, chord_t)
                    # Classic airfoil thickness envelope: thicker near 28% chord, sharp trailing edge
                    thick_env = math.sin(math.pi * (chord_t ** 0.65))
                    y = ym + camb * math.sin(math.pi * chord_t) + 0.5 * th * thick_env * math.sin(a)
                    ring.append((x, y, z))
                rings.append(ring)
            add_loft_to_bm(bm, rings, uv, (0.32, 0.60), (0.05, 0.72), cap_start=True, cap_end=True, flip=(side < 0))

            # B. Overlapping sculpted secondary flight feathers along trailing edge (z = 0.10..0.39)
            for k in range(7):
                f = k / 6.0
                zm = lerp(0.095, 0.385, f)
                rx = lerp(-0.04, -0.02, f)
                tx = lerp(-0.215, -0.195, f)
                tz = side * (zm + 0.015)
                _add_feather_blade(
                    bm, uv,
                    (rx, 0.279, side * zm),
                    (tx, 0.273, tz),
                    0.042, 0.052, 0.040, 0.008, (0, 1, 0),
                    (0.34, 0.58), (0.28, 0.85),
                )

            # C. 6 distinct slotted primary flight feathers fanning from wrist/primaries out to z = 0.63 m!
            primary_specs = [
                # (root_x, root_z_mag, tip_x, tip_z_mag, tip_y_lift)
                (0.085, 0.435, 0.115, 0.615, 0.024),
                (0.060, 0.450, 0.068, 0.642, 0.020),
                (0.032, 0.455, 0.012, 0.640, 0.014),
                (0.004, 0.450, -0.045, 0.618, 0.008),
                (-0.024, 0.438, -0.100, 0.582, 0.002),
                (-0.048, 0.420, -0.152, 0.535, -0.004),
            ]
            for rx, rzm, tx, tzm, tyl in primary_specs:
                _add_feather_blade(
                    bm, uv,
                    (rx, 0.282, side * rzm),
                    (tx, 0.282 + tyl, side * tzm),
                    0.026, 0.034, 0.016, 0.007, (0, 1, 0),
                    (0.36, 0.62), (0.52, 0.98),
                )

        def w_wing(pos, sh=j_sh, el=j_el, wr=j_wr, pr=j_pr):
            zm = abs(pos[2])
            if zm < 0.18:
                t = smoothstep((zm - 0.07) / 0.11)
                return [(2, (1.0 - t) * 0.25), (sh, 0.75 + 0.25 * t)]
            if zm < 0.36:
                t = smoothstep((zm - 0.18) / 0.10)
                return [(sh, 1.0 - t), (el, t)]
            if zm < 0.48:
                t = smoothstep((zm - 0.36) / 0.08)
                return [(el, 1.0 - t), (wr, t)]
            t = smoothstep((zm - 0.48) / 0.07)
            return [(wr, 1.0 - t), (pr, t)]

        parts.append((build_part_object(f"bird_wing_{tag}", make_wing, subsurf_levels=1), w_wing))

    # 5. Left & Right Raptor Legs + Yellow Tarsi + Grasping Talons (resting on y = 0.0)
    for tag, s, j_th, j_sn, j_ft in (("l", -1.0, 17, 18, 19), ("r", 1.0, 20, 21, 22)):
        def make_leg(bm, uv, side=s):
            z0 = side * 0.045
            # Feathered thigh + slender scaly yellow tarsus
            stations = [
                (0.21, -0.02, 0.034, 0.030),
                (0.15, -0.015, 0.024, 0.022),
                (0.10, -0.010, 0.012, 0.012),
                (0.05, -0.005, 0.009, 0.009),
                (0.012, 0.000, 0.010, 0.010),
            ]
            rings = [[(dx + rx * math.cos(2 * math.pi * j / 8), y, z0 + rz * math.sin(2 * math.pi * j / 8)) for j in range(8)] for y, dx, rx, rz in stations]
            add_loft_to_bm(bm, rings, uv, (0.85, 0.96), (0.65, 0.92), cap_start=True, cap_end=True, flip=True)
            # 3 forward toes + 1 rear hallux resting flat at y = 0.006
            for ang, length in ((-0.38, 0.052), (0.0, 0.062), (0.38, 0.050), (math.pi, 0.042)):
                tx = math.cos(ang) * length
                tz = z0 + math.sin(ang) * length
                _add_feather_blade(bm, uv, (0.0, 0.010, z0), (tx, 0.004, tz), 0.011, 0.009, 0.005, 0.009, (0, 1, 0), (0.85, 0.96), (0.65, 0.92))

        def w_leg(pos, th=j_th, sn=j_sn, ft=j_ft):
            _, y, _ = pos
            if y > 0.13:
                return [(th, 1.0)]
            if y > 0.03:
                t = smoothstep((0.13 - y) / 0.05)
                return [(th, 1.0 - t), (sn, t)]
            return [(ft, 1.0)]

        parts.append((build_part_object(f"bird_leg_{tag}", make_leg, subsurf_levels=0), w_leg))

    return parts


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
    # Wing parameters (symmetric or per-side):
    # shoulder: (flap_rx, sweep_ry, twist_rz) where flap_rx > 0 moves RIGHT wing down (mirrored for left!)
    sh_flap=0.0,
    sh_sweep=0.0,
    sh_twist=0.0,
    el_fold_y=0.0,
    el_flap_x=0.0,
    wr_fold_y=0.0,
    wr_flap_x=0.0,
    pr_fan_y=0.0,
    pr_lift_x=0.0,
    # Leg tuck: 0 = perched standing on y=0, 1 = retracted cleanly under tail in flight
    leg_tuck=0.0,
    leg_crouch=0.0,
):
    pose = [[list(j["rest"][0]), list(IDENT_Q), list(ONE_S)] for j in joints]
    # Root strictly in_place (X=0, Z=0, yaw=0); pitch & roll allowed!
    pose[0] = [[0.0, root_y, 0.0], list(q_euler_zxy(rz=root_pitch, rx=root_roll, ry=0.0)), list(ONE_S)]
    pose[2][1] = list(q_euler_zxy(rz=chest_pitch))
    pose[3][1] = list(q_euler_zxy(rz=neck_pitch, ry=neck_yaw))
    pose[4][1] = list(q_euler_zxy(rz=head_pitch, ry=head_yaw))
    pose[5][1] = list(q_axis("z", -beak_open))
    pose[6][1] = list(q_euler_zxy(rz=tail_pitch))
    pose[7][1] = list(q_axis("y", tail_spread))
    pose[8][1] = list(q_axis("y", -tail_spread))

    # Left (-1) and Right (+1) wings: mirror rx and ry cleanly!
    for s, j_sh, j_el, j_wr, j_pr in ((-1.0, 9, 10, 11, 12), (1.0, 13, 14, 15, 16)):
        pose[j_sh][1] = list(q_euler_zxy(rz=sh_twist, rx=s * sh_flap, ry=s * sh_sweep))
        pose[j_el][1] = list(q_euler_zxy(rz=0.0, rx=s * el_flap_x, ry=s * el_fold_y))
        pose[j_wr][1] = list(q_euler_zxy(rz=0.0, rx=s * wr_flap_x, ry=s * wr_fold_y))
        pose[j_pr][1] = list(q_euler_zxy(rz=0.0, rx=s * pr_lift_x, ry=s * pr_fan_y))

    # Legs: counter-rotate by -root_pitch when perched so talons stay level on the perch,
    # or tuck cleanly backward under the tail during flight!
    th_p = lerp(-root_pitch + 0.55 * leg_crouch, -1.25, leg_tuck)
    sn_p = lerp(-1.05 * leg_crouch, -0.35, leg_tuck)
    ft_p = lerp(0.50 * leg_crouch, -0.45, leg_tuck)
    for j_th, j_sn, j_ft in ((17, 18, 19), (20, 21, 22)):
        pose[j_th][1] = list(q_axis("z", th_p))
        pose[j_sn][1] = list(q_axis("z", sn_p))
        pose[j_ft][1] = list(q_axis("z", ft_p))

    return pose


# Canonical Z-fold wing angles for a sleek perched hawk (zero flank clipping!)
FOLDED_WING = dict(
    sh_flap=0.52,     # lower wing snugly along flank
    sh_sweep=-1.46,   # sweep humerus backward along torso
    sh_twist=-0.16,
    el_fold_y=2.66,   # fold forearm forward-inward
    el_flap_x=-0.16,
    wr_fold_y=-2.78,  # fold hand & primaries back cleanly over tail base
    wr_flap_x=-0.12,
    pr_fan_y=-0.22,
    pr_lift_x=0.0,
)


def sample_bird_flap(joints, t):
    """Rhythmic woodland raptor wingbeat: extended primary-splayed downstroke + wrist-folded upstroke."""
    ph = (t / FLAP_DUR) % 1.0
    ang = 2.0 * math.pi * ph
    # Downstroke is slightly faster/stronger than upstroke
    # ph=0: top of stroke; ph=0.48: bottom of stroke; ph=1.0: top
    flap = -0.10 - 0.68 * math.cos(ang)  # negative = wings UP, positive = wings DOWN
    # Upstroke (sin(ang) < 0): fold elbow and wrist slightly to reduce drag!
    up_t = max(0.0, -math.sin(ang))
    down_t = max(0.0, math.sin(ang))
    return _bird_pose(
        joints,
        root_y=0.24 - 0.045 * math.cos(ang - 0.5),
        root_pitch=0.05 + 0.08 * math.sin(ang),
        neck_pitch=-0.06 - 0.04 * math.sin(ang),
        head_pitch=0.04,
        tail_pitch=-0.06 - 0.06 * down_t,
        tail_spread=0.22 + 0.16 * down_t,
        sh_flap=flap,
        sh_sweep=0.14 * down_t - 0.18 * up_t,
        sh_twist=0.18 * down_t - 0.14 * up_t,
        el_fold_y=0.32 * up_t,
        el_flap_x=0.22 * math.sin(ang - 0.4),
        wr_fold_y=-0.42 * up_t,
        wr_flap_x=0.34 * math.sin(ang - 0.8),
        pr_fan_y=0.10 * down_t - 0.12 * up_t,
        pr_lift_x=-0.18 * down_t + 0.25 * up_t,
        leg_tuck=1.0,
    )


def sample_bird_glide(joints, t):
    """Soaring glide: cambered extended wings, slight dihedral, splayed primaries, fanned tail, subtle bank."""
    ph = 2.0 * math.pi * (t / GLIDE_DUR)
    return _bird_pose(
        joints,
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
    )


def sample_bird_takeoff(joints, t):
    """Perched folded wings -> crouch -> unfold -> launch wingbeats matching flap entry."""
    if t <= 0.45:
        # Perched upright with sleek folded wings and alert head look
        look = math.sin(2.0 * math.pi * t / 0.9)
        return _bird_pose(
            joints,
            root_y=0.24,
            root_pitch=0.46,
            neck_pitch=-0.30,
            head_pitch=-0.14,
            head_yaw=0.24 * look,
            tail_pitch=-0.42,
            tail_spread=-0.06,
            leg_tuck=0.0,
            leg_crouch=0.0,
            **FOLDED_WING,
        )
    if t <= 0.90:
        # Crouch forward and unfold wings from Z-fold to high launch spread
        u = smootherstep((t - 0.45) / 0.45)
        crouch = math.sin(math.pi * u)
        return _bird_pose(
            joints,
            root_y=lerp(0.24, 0.21, crouch),
            root_pitch=lerp(0.46, 0.22, u),
            neck_pitch=lerp(-0.30, -0.10, u),
            head_pitch=lerp(-0.14, 0.04, u),
            tail_pitch=lerp(-0.42, -0.12, u),
            tail_spread=lerp(-0.06, 0.34, u),
            sh_flap=lerp(FOLDED_WING["sh_flap"], -0.78, u),
            sh_sweep=lerp(FOLDED_WING["sh_sweep"], 0.12, u),
            sh_twist=lerp(FOLDED_WING["sh_twist"], 0.08, u),
            el_fold_y=lerp(FOLDED_WING["el_fold_y"], 0.0, u),
            el_flap_x=lerp(FOLDED_WING["el_flap_x"], -0.10, u),
            wr_fold_y=lerp(FOLDED_WING["wr_fold_y"], 0.0, u),
            wr_flap_x=lerp(FOLDED_WING["wr_flap_x"], -0.12, u),
            pr_fan_y=lerp(FOLDED_WING["pr_fan_y"], 0.10, u),
            pr_lift_x=lerp(FOLDED_WING["pr_lift_x"], -0.12, u),
            leg_tuck=0.0,
            leg_crouch=0.85 * crouch,
        )
    # 0.90..1.80s: Explosive push-off + 1.25 launch strokes blending seamlessly into flap(t=0)
    u = (t - 0.90) / 0.90
    # 1.0 full launch cycle from top -> deep downstroke -> upstroke -> top (matches flap t=0!)
    ang = 2.0 * math.pi * u
    tuck = smootherstep(min(1.0, u / 0.55))
    flap = -0.10 - 0.72 * math.cos(ang)
    up_t = max(0.0, -math.sin(ang))
    down_t = max(0.0, math.sin(ang))
    return _bird_pose(
        joints,
        root_y=0.24 - 0.05 * math.cos(ang - 0.4),
        root_pitch=lerp(0.22, 0.08, u) + 0.09 * math.sin(ang),
        neck_pitch=-0.08 - 0.04 * math.sin(ang),
        head_pitch=0.04,
        tail_pitch=-0.10 - 0.06 * down_t,
        tail_spread=0.34 + 0.08 * down_t,
        sh_flap=flap,
        sh_sweep=0.16 * down_t - 0.18 * up_t,
        sh_twist=0.20 * down_t - 0.14 * up_t,
        el_fold_y=0.30 * up_t,
        el_flap_x=0.22 * math.sin(ang - 0.4),
        wr_fold_y=-0.40 * up_t,
        wr_flap_x=0.32 * math.sin(ang - 0.8),
        pr_fan_y=0.10 * down_t - 0.12 * up_t,
        pr_lift_x=-0.18 * down_t + 0.24 * up_t,
        leg_tuck=tuck,
        leg_crouch=0.0,
    )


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
    """Build complete woodland hawk master, textures, glTF, packed clip, and standalone named clips."""
    reset_scene()
    out_dir.mkdir(parents=True, exist_ok=True)
    albedo_path, normal_path = generate_bird_textures(out_dir)
    joints = bird_skeleton()
    parts = build_bird_geometry(joints)
    arm_obj = create_blender_armature("bird_armature", joints)
    vertices, triangles = extract_skinned_mesh(parts, joints)
    blend_path, gltf_path = attach_material_and_export("bird", parts, arm_obj, albedo_path, normal_path, out_dir)

    def sample_clip(fn, dur, loop):
        n = int(round(dur * KEY_RATE))
        frames = [fn(joints, i / KEY_RATE) for i in range(n)]
        if loop:
            frames.append(frames[0])
        else:
            frames.append(fn(joints, dur))
        return frames

    takeoff_poses = sample_clip(sample_bird_takeoff, TAKEOFF_DUR, loop=False)
    flap_poses = sample_clip(sample_bird_flap, FLAP_DUR, loop=True)
    glide_poses = sample_clip(sample_bird_glide, GLIDE_DUR, loop=True)

    _write_thanim(out_dir / "bird_takeoff.thanim", joints, vertices, triangles, TAKEOFF_DUR, takeoff_poses)
    _write_thanim(out_dir / "bird_flap.thanim", joints, vertices, triangles, FLAP_DUR, flap_poses)
    _write_thanim(out_dir / "bird_glide.thanim", joints, vertices, triangles, GLIDE_DUR, glide_poses)

    # Packed timeline: takeoff [0..1.8], flap [1.8..2.52], glide [2.52..4.52]
    packed_dur = TAKEOFF_DUR + FLAP_DUR + GLIDE_DUR
    packed_poses = takeoff_poses[:-1] + flap_poses[:-1] + glide_poses
    _write_thanim(out_dir / "bird.thanim", joints, vertices, triangles, packed_dur, packed_poses)

    # Measure folded vs extended wingspan from primaries joints (12 and 16 + 0.11m tip offset)
    def measure_span(frame):
        w = fk_world_positions(joints, frame)
        lp = w[12][0]
        rp = w[16][0]
        l_tip = q_rot_vec(w[12][1], (0.0, 0.0, -0.11))
        r_tip = q_rot_vec(w[16][1], (0.0, 0.0, 0.11))
        lz = lp[2] + l_tip[2]
        rz = rp[2] + r_tip[2]
        # Also check elbow/wrist width for folded silhouette
        zs = [w[j][0][2] for j in (9, 10, 11, 12, 13, 14, 15, 16)] + [lz, rz]
        return max(zs) - min(zs)

    folded_span = measure_span(takeoff_poses[0])
    glide_span = measure_span(glide_poses[0])
    flap_max_span = max(measure_span(f) for f in flap_poses)

    return {
        "species": "Woodland red-tailed hawk",
        "joints": len(joints),
        "vertices": len(vertices),
        "triangles": len(triangles),
        "blend": blend_path.name,
        "gltf": gltf_path.name,
        "albedo": albedo_path.name,
        "normal": normal_path.name,
        "folded_width_m": round(folded_span, 4),
        "glide_wingspan_m": round(glide_span, 4),
        "flap_max_wingspan_m": round(flap_max_span, 4),
        "clips": {
            "takeoff": {"file": "bird_takeoff.thanim", "start_s": 0.0, "duration_s": TAKEOFF_DUR},
            "flap": {"file": "bird_flap.thanim", "start_s": TAKEOFF_DUR, "duration_s": FLAP_DUR},
            "glide": {"file": "bird_glide.thanim", "start_s": TAKEOFF_DUR + FLAP_DUR, "duration_s": GLIDE_DUR},
        },
    }
