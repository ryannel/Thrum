"""Build the editable Woodland Deer Buck master, textures, glTF, and named clips in Blender 5.2.3 LTS."""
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
    q_mul,
    q_norm,
    q_rot_vec,
    reset_scene,
    smootherstep,
    smoothstep,
    write_png_rgba,
)

KEY_RATE = 60
IDLE_DUR = 2.4
WALK_DUR = 1.4
DRINK_DUR = 4.4
WALK_STANCE = 0.68
WALK_STRIDE = 0.46
WALK_SPEED = WALK_STRIDE / (WALK_STANCE * WALK_DUR)  # 0.4832 m/s exact stance-matched speed


def generate_deer_textures(out_dir: Path):
    """Generate deterministic 1024x1024 sRGB fur coat albedo and linear tangent-space normal map."""
    size = 1024
    y_idx, x_idx = np.mgrid[0:size, 0:size].astype(np.float32)
    u = x_idx / size
    v = y_idx / size  # wgpu/glTF top-left UV origin: v=0 top row, v=1 bottom row

    # Multi-frequency deterministic fur grain (stretched along fur flow direction)
    grain1 = np.sin(u * 420.0 + np.sin(v * 95.0) * 1.4) * 0.5 + 0.5
    grain2 = np.sin(u * 190.0 - v * 280.0 + np.cos(u * 60.0) * 2.1) * 0.5 + 0.5
    grain3 = np.sin(u * 85.0 + v * 130.0) * 0.5 + 0.5
    fur = 0.50 * grain1 + 0.30 * grain2 + 0.20 * grain3
    dapple = np.sin(u * 38.0 + 0.7) * np.cos(v * 32.0 - 0.4) * 0.5 + 0.5

    r = np.zeros((size, size), dtype=np.float32)
    g = np.zeros((size, size), dtype=np.float32)
    b = np.zeros((size, size), dtype=np.float32)

    # Region 1 [0.00..0.31]: Torso (v=0 creamy belly, v=0.55 warm russet flank, v=1.0 dark umber spine)
    m1 = u < 0.31
    belly_t = np.clip((v - 0.14) / 0.26, 0.0, 1.0)
    spine_t = np.clip((v - 0.78) / 0.22, 0.0, 1.0)
    flank_r = 0.56 + 0.07 * fur + 0.04 * dapple
    flank_g = 0.34 + 0.05 * fur + 0.03 * dapple
    flank_b = 0.18 + 0.03 * fur
    belly_r = 0.84 + 0.05 * fur
    belly_g = 0.76 + 0.05 * fur
    belly_b = 0.62 + 0.04 * fur
    spine_r = 0.28 + 0.04 * fur
    spine_g = 0.18 + 0.03 * fur
    spine_b = 0.11 + 0.02 * fur
    r1 = belly_r * (1.0 - belly_t) + flank_r * belly_t
    g1 = belly_g * (1.0 - belly_t) + flank_g * belly_t
    b1 = belly_b * (1.0 - belly_t) + flank_b * belly_t
    r1 = r1 * (1.0 - spine_t) + spine_r * spine_t
    g1 = g1 * (1.0 - spine_t) + spine_g * spine_t
    b1 = b1 * (1.0 - spine_t) + spine_b * spine_t
    r[m1], g[m1], b[m1] = r1[m1], g1[m1], b1[m1]

    # Region 2 [0.31..0.49]: Neck & head (pale throat at low v, warm chestnut crown at high v)
    m2 = (u >= 0.31) & (u < 0.49)
    throat_t = np.clip((v - 0.18) / 0.24, 0.0, 1.0)
    r2 = (0.78 + 0.05 * fur) * (1.0 - throat_t) + (0.50 + 0.07 * fur) * throat_t
    g2 = (0.70 + 0.04 * fur) * (1.0 - throat_t) + (0.31 + 0.05 * fur) * throat_t
    b2 = (0.57 + 0.04 * fur) * (1.0 - throat_t) + (0.17 + 0.03 * fur) * throat_t
    r[m2], g[m2], b[m2] = r2[m2], g2[m2], b2[m2]

    # Region 3 [0.49..0.65]: Rump patch & tail (bright cream-white underside at low v, dark brown top at high v)
    m3 = (u >= 0.49) & (u < 0.65)
    top_t = np.clip((v - 0.55) / 0.25, 0.0, 1.0)
    r3 = (0.91 + 0.03 * fur) * (1.0 - top_t) + (0.32 + 0.05 * fur) * top_t
    g3 = (0.87 + 0.03 * fur) * (1.0 - top_t) + (0.21 + 0.04 * fur) * top_t
    b3 = (0.78 + 0.03 * fur) * (1.0 - top_t) + (0.13 + 0.03 * fur) * top_t
    r[m3], g[m3], b[m3] = r3[m3], g3[m3], b3[m3]

    # Region 4 [0.65..0.79]: Legs (v=1 upper russet -> v=0.22 tawny lower -> v<0.14 dark espresso hoof)
    m4 = (u >= 0.65) & (u < 0.79)
    hoof_t = np.clip((0.14 - v) / 0.04, 0.0, 1.0)
    lower_t = np.clip((v - 0.20) / 0.55, 0.0, 1.0)
    leg_r = (0.44 + 0.05 * fur) * (1.0 - lower_t) + (0.57 + 0.06 * fur) * lower_t
    leg_g = (0.29 + 0.04 * fur) * (1.0 - lower_t) + (0.36 + 0.04 * fur) * lower_t
    leg_b = (0.18 + 0.03 * fur) * (1.0 - lower_t) + (0.20 + 0.03 * fur) * lower_t
    r4 = leg_r * (1.0 - hoof_t) + (0.11 + 0.02 * fur) * hoof_t
    g4 = leg_g * (1.0 - hoof_t) + (0.09 + 0.02 * fur) * hoof_t
    b4 = leg_b * (1.0 - hoof_t) + (0.08 + 0.02 * fur) * hoof_t
    r[m4], g[m4], b[m4] = r4[m4], g4[m4], b4[m4]

    # Region 5 [0.79..0.91]: Antlers (dark pearled base at low v, warm ivory-tan tips at high v)
    m5 = (u >= 0.79) & (u < 0.91)
    tip_t = np.clip(v, 0.0, 1.0)
    ridge = np.sin(u * 260.0) * 0.04
    r5 = 0.44 + 0.34 * tip_t + ridge
    g5 = 0.37 + 0.33 * tip_t + ridge
    b5 = 0.28 + 0.29 * tip_t + ridge
    r[m5], g[m5], b[m5] = r5[m5], g5[m5], b5[m5]

    # Region 6 [0.91..1.00]: Muzzle/eyes/inner-ear (v<0.45 black wet nose/eye, v>=0.55 pale inner ear)
    m6 = u >= 0.91
    ear_t = np.clip((v - 0.48) / 0.08, 0.0, 1.0)
    r6 = 0.08 * (1.0 - ear_t) + (0.76 + 0.05 * fur) * ear_t
    g6 = 0.07 * (1.0 - ear_t) + (0.64 + 0.05 * fur) * ear_t
    b6 = 0.07 * (1.0 - ear_t) + (0.54 + 0.04 * fur) * ear_t
    r[m6], g[m6], b[m6] = r6[m6], g6[m6], b6[m6]

    rgba = np.zeros((size, size, 4), dtype=np.uint8)
    rgba[..., 0] = np.clip(r * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 1] = np.clip(g * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 2] = np.clip(b * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 3] = 255
    albedo_path = out_dir / "deer_coat.png"
    write_png_rgba(albedo_path, rgba)

    # Tangent-space fur normal map (subtle hair-direction micro-relief)
    height = 0.55 * grain1 + 0.30 * grain2 + 0.15 * grain3
    dh_dx = np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)
    dh_dy = np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)
    strength = 0.55
    nx = -dh_dx * strength
    ny = -dh_dy * strength
    nz = np.ones_like(nx)
    inv_len = 1.0 / np.sqrt(nx * nx + ny * ny + nz * nz)
    n_rgba = np.zeros((size, size, 4), dtype=np.uint8)
    n_rgba[..., 0] = np.clip((nx * inv_len * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    n_rgba[..., 1] = np.clip((ny * inv_len * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    n_rgba[..., 2] = np.clip((nz * inv_len * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)
    n_rgba[..., 3] = 255
    normal_path = out_dir / "deer_coat_normal.linear.png"
    write_png_rgba(normal_path, n_rgba)
    return albedo_path, normal_path


def deer_skeleton():
    """27-joint parent-first Y-up woodland deer skeleton with flat-sole hoof joints and jaw."""
    joints = []

    def add(name, parent, offset):
        idx = len(joints)
        joints.append({"name": name, "parent": parent, "rest": [list(offset), list(IDENT_Q), list(ONE_S)]})
        return idx

    # World rest positions for reference:
    # root: (0.0, 0.86, 0.0)
    # pelvis: (-0.28, 0.86, 0.0)
    # spine: (0.04, 0.86, 0.0)
    # chest: (0.32, 0.84, 0.0)
    # neck_base: (0.46, 0.86, 0.0)
    # neck_mid: (0.58, 1.06, 0.0)
    # head: (0.69, 1.23, 0.0)
    # jaw: (0.73, 1.155, 0.0)
    add("root", None, (0.0, 0.86, 0.0))                 # 0
    add("pelvis", 0, (-0.28, 0.0, 0.0))                 # 1
    add("spine", 1, (0.32, 0.0, 0.0))                   # 2
    add("chest", 2, (0.28, -0.02, 0.0))                 # 3
    add("neck_base", 3, (0.14, 0.02, 0.0))              # 4
    add("neck_mid", 4, (0.12, 0.20, 0.0))               # 5
    add("head", 5, (0.11, 0.17, 0.0))                   # 6
    add("jaw", 6, (0.04, -0.075, 0.0))                  # 7
    add("ear_l", 6, (-0.02, 0.055, -0.055))             # 8
    add("ear_r", 6, (-0.02, 0.055, 0.055))              # 9
    add("tail", 1, (-0.24, 0.03, 0.0))                  # 10

    # Forelegs attached to chest (0.32, 0.84, 0.0):
    # shoulder world: (0.34, 0.78, ±0.125)
    # knee/elbow-lower world: (0.34, 0.40, ±0.125)  (upper length = 0.38)
    # pastern/fetlock world: (0.34, 0.09, ±0.125)   (lower length = 0.31)
    # hoof sole world: (0.36, 0.00, ±0.125)         (pastern height = 0.09)
    for tag, z in (("fl", -0.125), ("fr", 0.125)):
        u = add(f"leg_{tag}_upper", 3, (0.02, -0.06, z))
        l = add(f"leg_{tag}_lower", u, (0.0, -0.38, 0.0))
        p = add(f"leg_{tag}_pastern", l, (0.0, -0.31, 0.0))
        add(f"leg_{tag}_hoof", p, (0.02, -0.09, 0.0))

    # Hindlegs attached to pelvis (-0.28, 0.86, 0.0):
    # hip world: (-0.38, 0.81, ±0.135)
    # hock world: (-0.44, 0.41, ±0.135)  (upper length = 0.40447)
    # pastern world: (-0.38, 0.09, ±0.135) (lower length = 0.32558)
    # hoof sole world: (-0.36, 0.00, ±0.135)
    for tag, z in (("bl", -0.135), ("br", 0.135)):
        u = add(f"leg_{tag}_upper", 1, (-0.10, -0.05, z))
        l = add(f"leg_{tag}_lower", u, (-0.06, -0.40, 0.0))
        p = add(f"leg_{tag}_pastern", l, (0.06, -0.32, 0.0))
        add(f"leg_{tag}_hoof", p, (0.02, -0.09, 0.0))

    assert len(joints) == 27
    return joints


def _organic_ring(cx, cy, cz, rx_top, rx_bot, rz, n_sides=16, pitch=0.0, flat_bottom=0.0):
    """Build an anatomically asymmetric oval ring in the YZ plane (tilted by pitch around Z)."""
    pts = []
    cp, sp = math.cos(pitch), math.sin(pitch)
    for j in range(n_sides):
        a = 2.0 * math.pi * j / n_sides
        ca, sa = math.cos(a), math.sin(a)
        # sa > 0 is dorsal (+Y), sa < 0 is ventral (-Y)
        ry = rx_top if sa >= 0.0 else rx_bot
        ly = ry * sa
        if flat_bottom > 0.0 and sa < -0.5:
            ly = lerp(ly, -rx_bot * (1.0 - flat_bottom), (-sa - 0.5) * 2.0)
        lz = rz * ca
        # Rotate (0, ly) by pitch around Z
        px = cx - ly * sp
        py = cy + ly * cp
        pz = cz + lz
        pts.append((px, py, pz))
    return pts


def build_deer_geometry(joints):
    """Construct sculpted, subdivided organic deer parts in Blender and assign smooth 4-bone weights."""
    parts = []

    # 1. Torso (pelvis -> loin -> ribcage -> sloping brisket/chest)
    def make_torso(bm, uv):
        # (x, cy, ry_top, ry_bot, rz, pitch)
        profile = [
            (-0.56, 0.85, 0.03, 0.03, 0.035, 0.0),
            (-0.52, 0.86, 0.095, 0.11, 0.105, -0.10),
            (-0.42, 0.85, 0.135, 0.16, 0.145, -0.05),
            (-0.28, 0.83, 0.145, 0.175, 0.155, 0.0),
            (-0.10, 0.80, 0.135, 0.165, 0.145, 0.02),
            (0.08, 0.78, 0.155, 0.195, 0.158, 0.03),
            (0.26, 0.77, 0.180, 0.215, 0.165, 0.05),
            (0.42, 0.78, 0.160, 0.190, 0.148, 0.12),
            (0.53, 0.80, 0.100, 0.125, 0.105, 0.22),
            (0.58, 0.82, 0.035, 0.040, 0.045, 0.25),
        ]
        rings = []
        for x, cy, rt, rb, rz, pt in profile:
            rings.append(_organic_ring(x, cy, 0.0, rt, rb, rz, n_sides=16, pitch=pt))
        # Map torso UV: u in [0.02, 0.29], v varies around circumference (belly=low v, spine=high v)
        # Swap UV mapping slightly so v follows dorsal/ventral!
        n_rings = len(rings)
        n_sides = len(rings[0])
        vrings = [[bm.verts.new(Vector(p)) for p in r] for r in rings]
        for k in range(n_rings - 1):
            u0 = lerp(0.02, 0.29, k / (n_rings - 1))
            u1 = lerp(0.02, 0.29, (k + 1) / (n_rings - 1))
            # Rump patch at back end uses region 3!
            if k <= 1:
                u0, u1 = lerp(0.51, 0.62, k / 2.0), lerp(0.51, 0.62, (k + 1) / 2.0)
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                a0 = 2.0 * math.pi * j / n_sides
                a1 = 2.0 * math.pi * jn / n_sides
                v0 = 0.5 + 0.46 * math.sin(a0)
                v1 = 0.5 + 0.46 * math.sin(a1)
                f = bm.faces.new((vrings[k][j], vrings[k][jn], vrings[k + 1][jn], vrings[k + 1][j]))
                f.smooth = True
                for loop, uvc in zip(f.loops, ((u0, v0), (u0, v1), (u1, v1), (u1, v0))):
                    loop[uv].uv = uvc
        # Cap ends
        for end_idx, flip in ((0, True), (n_rings - 1, False)):
            c = sum((Vector(p) for p in rings[end_idx]), Vector((0, 0, 0))) / n_sides
            vc = bm.verts.new(c)
            uu = 0.54 if end_idx == 0 else 0.27
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                tri = (vc, vrings[end_idx][j], vrings[end_idx][jn]) if flip else (vc, vrings[end_idx][jn], vrings[end_idx][j])
                f = bm.faces.new(tri)
                f.smooth = True
                for loop in f.loops:
                    loop[uv].uv = (uu, 0.45)

    def w_torso(pos):
        x, y, _ = pos
        if x < -0.14:
            t = smoothstep((x - (-0.32)) / 0.24)
            return [(1, 1.0 - t), (2, t)]
        if x < 0.20:
            t = smoothstep((x - (-0.05)) / 0.30)
            return [(2, 1.0 - t), (3, t)]
        t = smoothstep((x - 0.44) / 0.16)
        return [(3, 1.0 - t), (4, t * 0.45)]

    parts.append((build_part_object("deer_torso", make_torso, subsurf_levels=1), w_torso))

    # 2. Neck (sweeping gracefully from deep inside chest up to poll with seamless collar)
    def make_neck(bm, uv):
        profile = [
            (0.32, 0.77, 0.148, 0.168, 0.136, 0.35),
            (0.41, 0.82, 0.125, 0.138, 0.112, 0.55),
            (0.48, 0.90, 0.102, 0.112, 0.092, 0.65),
            (0.56, 1.01, 0.086, 0.092, 0.076, 0.72),
            (0.63, 1.13, 0.076, 0.080, 0.066, 0.75),
            (0.69, 1.22, 0.070, 0.072, 0.064, 0.58),
        ]
        rings = [_organic_ring(x, cy, 0.0, rt, rb, rz, n_sides=14, pitch=pt) for x, cy, rt, rb, rz, pt in profile]
        n_rings, n_sides = len(rings), len(rings[0])
        vrings = [[bm.verts.new(Vector(p)) for p in r] for r in rings]
        for k in range(n_rings - 1):
            u0 = lerp(0.33, 0.47, k / (n_rings - 1))
            u1 = lerp(0.33, 0.47, (k + 1) / (n_rings - 1))
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                a0 = 2.0 * math.pi * j / n_sides
                a1 = 2.0 * math.pi * jn / n_sides
                v0 = 0.5 + 0.44 * math.sin(a0)
                v1 = 0.5 + 0.44 * math.sin(a1)
                f = bm.faces.new((vrings[k][j], vrings[k][jn], vrings[k + 1][jn], vrings[k + 1][j]))
                f.smooth = True
                for loop, uvc in zip(f.loops, ((u0, v0), (u0, v1), (u1, v1), (u1, v0))):
                    loop[uv].uv = uvc

    def w_neck(pos):
        x, y, _ = pos
        # Smooth axial distance along neck from chest collar (0.34, 0.78) to poll (0.69, 1.22)
        s = (x - 0.34) * 0.62 + (y - 0.78) * 0.78
        if s < 0.22:
            t = smoothstep(s / 0.22)
            return [(3, 1.0 - t), (4, t)]
        if s < 0.42:
            t = smoothstep((s - 0.22) / 0.20)
            return [(4, 1.0 - t), (5, t)]
        t = smoothstep((s - 0.42) / 0.14)
        return [(5, 1.0 - t), (6, t)]

    parts.append((build_part_object("deer_neck", make_neck, subsurf_levels=1), w_neck))

    # 3. Upper Head + Cranium + Snout + Nose Pad
    def make_head(bm, uv):
        profile = [
            (0.64, 1.24, 0.050, 0.055, 0.056, -0.15),
            (0.70, 1.245, 0.068, 0.072, 0.072, -0.20),
            (0.76, 1.235, 0.064, 0.058, 0.066, -0.25),
            (0.83, 1.205, 0.044, 0.032, 0.046, -0.28),
            (0.90, 1.178, 0.034, 0.022, 0.036, -0.25),
            (0.955, 1.162, 0.024, 0.018, 0.028, -0.18),
            (0.972, 1.158, 0.012, 0.010, 0.016, -0.10),
        ]
        rings = [_organic_ring(x, cy, 0.0, rt, rb, rz, n_sides=14, pitch=pt) for x, cy, rt, rb, rz, pt in profile]
        n_rings, n_sides = len(rings), len(rings[0])
        vrings = [[bm.verts.new(Vector(p)) for p in r] for r in rings]
        for k in range(n_rings - 1):
            is_nose = k >= n_rings - 3
            u0 = 0.93 if is_nose else lerp(0.35, 0.47, k / (n_rings - 2))
            u1 = 0.98 if is_nose else lerp(0.35, 0.47, (k + 1) / (n_rings - 2))
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                a0 = 2.0 * math.pi * j / n_sides
                a1 = 2.0 * math.pi * jn / n_sides
                v0 = 0.22 if is_nose else (0.52 + 0.36 * math.sin(a0))
                v1 = 0.22 if is_nose else (0.52 + 0.36 * math.sin(a1))
                f = bm.faces.new((vrings[k][j], vrings[k][jn], vrings[k + 1][jn], vrings[k + 1][j]))
                f.smooth = True
                for loop, uvc in zip(f.loops, ((u0, v0), (u0, v1), (u1, v1), (u1, v0))):
                    loop[uv].uv = uvc
        # Cap front nose & back occiput
        for end_idx, flip, uvc in ((0, True, (0.40, 0.65)), (n_rings - 1, False, (0.95, 0.20))):
            c = sum((Vector(p) for p in rings[end_idx]), Vector((0, 0, 0))) / n_sides
            vc = bm.verts.new(c)
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                tri = (vc, vrings[end_idx][j], vrings[end_idx][jn]) if flip else (vc, vrings[end_idx][jn], vrings[end_idx][j])
                f = bm.faces.new(tri)
                f.smooth = True
                for loop in f.loops:
                    loop[uv].uv = uvc

        # Dark glossy eyes on left & right brow
        for side in (-1.0, 1.0):
            ret = bmesh.ops.create_uvsphere(bm, u_segments=10, v_segments=8, radius=0.016)
            for v in ret["verts"]:
                v.co.x += 0.775
                v.co.y += 1.242
                v.co.z += side * 0.056
            for f in bm.faces:
                if all(v in ret["verts"] for v in f.verts):
                    f.smooth = True
                    for loop in f.loops:
                        loop[uv].uv = (0.95, 0.15)

    parts.append((build_part_object("deer_head", make_head, subsurf_levels=1), lambda _p: [(6, 1.0)]))

    # 4. Articulated Lower Jaw (joint 7) — tucked flush against upper snout at rest
    def make_jaw(bm, uv):
        profile = [
            (0.71, 1.192, 0.024, 0.028, 0.044, -0.22),
            (0.78, 1.180, 0.022, 0.025, 0.036, -0.25),
            (0.86, 1.162, 0.017, 0.020, 0.028, -0.25),
            (0.925, 1.148, 0.013, 0.015, 0.022, -0.18),
            (0.945, 1.145, 0.006, 0.008, 0.012, -0.10),
        ]
        rings = [_organic_ring(x, cy, 0.0, rt, rb, rz, n_sides=10, pitch=pt) for x, cy, rt, rb, rz, pt in profile]
        add_loft_to_bm(bm, rings, uv, (0.34, 0.44), (0.14, 0.34), cap_start=True, cap_end=True)

    parts.append((build_part_object("deer_jaw", make_jaw, subsurf_levels=1), lambda _p: [(7, 1.0)]))

    # 5. Cupped Deer Ears (joints 8 and 9)
    for side, j_idx, tag in ((-1.0, 8, "l"), (1.0, 9, "r")):
        def make_ear(bm, uv, s=side):
            # Ear rises from (0.67, 1.285, s*0.055) outward and backward-upward
            steps = [
                (0.00, 0.018, 0.014, 0.000),
                (0.04, 0.036, 0.016, 0.006),
                (0.09, 0.042, 0.014, 0.010),
                (0.14, 0.028, 0.010, 0.006),
                (0.175, 0.008, 0.005, 0.000),
            ]
            rings = []
            for d, w, t, cup in steps:
                cx = 0.67 - d * 0.28
                cy = 1.285 + d * 0.78
                cz = s * (0.055 + d * 0.56)
                ring = []
                for j in range(10):
                    a = 2.0 * math.pi * j / 10
                    # Cupped concave front face (+X)
                    lx = t * math.cos(a) - cup * (math.sin(a) ** 2)
                    lw = w * math.sin(a)
                    ring.append((cx + lx, cy + lw * 0.45, cz + s * lw * 0.55))
                rings.append(ring)
            add_loft_to_bm(bm, rings, uv, (0.93, 0.98), (0.62, 0.88), cap_start=True, cap_end=True)

        parts.append((build_part_object(f"deer_ear_{tag}", make_ear, subsurf_levels=1), lambda _p, ji=j_idx: [(ji, 1.0)]))

    # 6. Graceful 3-tine Woodland Buck Antlers (attached to head joint 6)
    def make_antlers(bm, uv):
        def add_tine(ctrl_pts, radii):
            rings = []
            for i, (pt, rad) in enumerate(zip(ctrl_pts, radii)):
                p = Vector(pt)
                if i == 0:
                    tangent = (Vector(ctrl_pts[1]) - p).normalized()
                elif i == len(ctrl_pts) - 1:
                    tangent = (p - Vector(ctrl_pts[i - 1])).normalized()
                else:
                    tangent = (Vector(ctrl_pts[i + 1]) - Vector(ctrl_pts[i - 1])).normalized()
                up = Vector((0, 0, 1)) if abs(tangent.z) < 0.9 else Vector((1, 0, 0))
                b1 = tangent.cross(up).normalized()
                b2 = tangent.cross(b1).normalized()
                ring = []
                for j in range(8):
                    a = 2.0 * math.pi * j / 8
                    v = p + (b1 * math.cos(a) + b2 * math.sin(a)) * rad
                    ring.append((v.x, v.y, v.z))
                rings.append(ring)
            add_loft_to_bm(bm, rings, uv, (0.81, 0.89), (0.05, 0.95), cap_start=True, cap_end=True)

        for s in (-1.0, 1.0):
            # Main beam sweeping up, back, outward, then forward
            beam = [
                (0.71, 1.295, s * 0.038),
                (0.68, 1.375, s * 0.085),
                (0.64, 1.445, s * 0.145),
                (0.66, 1.505, s * 0.185),
                (0.72, 1.545, s * 0.175),
                (0.76, 1.565, s * 0.155),
            ]
            add_tine(beam, [0.015, 0.012, 0.010, 0.0085, 0.006, 0.0025])
            # Brow tine forward
            brow = [
                (0.69, 1.355, s * 0.072),
                (0.75, 1.390, s * 0.085),
                (0.80, 1.425, s * 0.078),
            ]
            add_tine(brow, [0.009, 0.0065, 0.0025])
            # Rear/upper tine
            rear = [
                (0.645, 1.460, s * 0.155),
                (0.585, 1.515, s * 0.195),
                (0.560, 1.565, s * 0.210),
            ]
            add_tine(rear, [0.0085, 0.006, 0.0025])

    parts.append((build_part_object("deer_antlers", make_antlers, subsurf_levels=1), lambda _p: [(6, 1.0)]))

    # 7. Tail (joint 10)
    def make_tail(bm, uv):
        profile = [
            (-0.50, 0.89, 0.032, 0.030, 0.036, 0.40),
            (-0.56, 0.85, 0.026, 0.024, 0.034, 0.85),
            (-0.59, 0.78, 0.018, 0.016, 0.026, 1.25),
            (-0.60, 0.73, 0.008, 0.008, 0.010, 1.40),
        ]
        rings = [_organic_ring(x, cy, 0.0, rt, rb, rz, n_sides=10, pitch=pt) for x, cy, rt, rb, rz, pt in profile]
        add_loft_to_bm(bm, rings, uv, (0.52, 0.62), (0.15, 0.85), cap_start=True, cap_end=True)

    parts.append((build_part_object("deer_tail", make_tail, subsurf_levels=1), lambda _p: [(10, 1.0)]))

    # 8. Four Sculpted Ungulate Legs with Flat Cloven Hooves resting at y = 0.0
    leg_specs = [
        # (tag, is_front, base_x, base_z, parent_body, j_upper, j_lower, j_pastern, j_hoof)
        ("fl", True, 0.34, -0.125, 3, 11, 12, 13, 14),
        ("fr", True, 0.34, 0.125, 3, 15, 16, 17, 18),
        ("bl", False, -0.38, -0.135, 1, 19, 20, 21, 22),
        ("br", False, -0.38, 0.135, 1, 23, 24, 25, 26),
    ]
    for tag, is_front, bx, bz, j_body, ju, jl, jp, jh in leg_specs:
        def make_leg(bm, uv, front=is_front, x0=bx, z0=bz):
            # (y, dx_from_x0, rx, rz) from hip/shoulder down to flat hoof sole at y = 0.0
            if front:
                stations = [
                    (0.84, -0.02, 0.075, 0.038),  # upper shoulder tucked flush inside chest
                    (0.74, -0.01, 0.082, 0.052),  # muscular shoulder
                    (0.60, -0.02, 0.058, 0.044),  # elbow
                    (0.48, 0.00, 0.044, 0.036),   # forearm
                    (0.40, 0.005, 0.038, 0.032),  # knee/carpus
                    (0.32, 0.00, 0.028, 0.025),   # upper cannon
                    (0.20, 0.00, 0.024, 0.022),   # slender cannon
                    (0.11, -0.005, 0.028, 0.025), # fetlock
                    (0.055, 0.012, 0.026, 0.024), # pastern
                    (0.032, 0.022, 0.032, 0.027), # hoof coronet
                    (0.004, 0.030, 0.038, 0.030), # hoof wall
                    (0.000, 0.030, 0.036, 0.028), # flat hoof sole at exact y = 0.0
                ]
            else:
                stations = [
                    (0.88, 0.01, 0.095, 0.042),   # haunch tucked flush inside pelvis
                    (0.76, 0.02, 0.105, 0.058),   # muscular thigh
                    (0.62, 0.025, 0.076, 0.050),  # stifle forward
                    (0.50, -0.025, 0.054, 0.042), # gaskin sweeping back
                    (0.41, -0.060, 0.046, 0.034), # prominent hock
                    (0.32, -0.040, 0.030, 0.026), # upper metatarsus
                    (0.20, -0.018, 0.025, 0.023), # slender cannon
                    (0.11, -0.004, 0.028, 0.025), # fetlock
                    (0.055, 0.012, 0.026, 0.024), # pastern
                    (0.032, 0.022, 0.032, 0.027), # hoof coronet
                    (0.004, 0.030, 0.038, 0.030), # hoof wall
                    (0.000, 0.030, 0.036, 0.028), # flat hoof sole at exact y = 0.0
                ]
            rings = []
            for y, dx, rx, rz in stations:
                ring = []
                for j in range(12):
                    a = 2.0 * math.pi * j / 12
                    ring.append((x0 + dx + rx * math.cos(a), y, z0 + rz * math.sin(a)))
                rings.append(ring)
            # Flip winding so normals point outward (rings go top->bottom)
            add_loft_to_bm(bm, rings, uv, (0.67, 0.77), (0.95, 0.02), cap_start=True, cap_end=True, flip=True)

        def w_leg(pos, jb=j_body, u=ju, l=jl, p=jp, h=jh):
            _, y, _ = pos
            if y >= 0.72:
                t = smoothstep((0.86 - y) / 0.14)
                return [(jb, 1.0 - t), (u, t)]
            if y >= 0.35:
                t = smoothstep((0.46 - y) / 0.11)
                return [(u, 1.0 - t), (l, t)]
            if y >= 0.085:
                t = smoothstep((0.14 - y) / 0.055)
                return [(l, 1.0 - t), (p, t)]
            if y >= 0.032:
                t = smoothstep((0.085 - y) / 0.053)
                return [(p, 1.0 - t), (h, t)]
            # Entire hoof wall & sole strictly owned by hoof joint so sole stays mathematically flat!
            return [(h, 1.0)]

        # Use subsurf_levels=0 on legs? No, subsurf_levels=1 with clamped y>=0 keeps hooves crisp & smooth!
        leg_obj = build_part_object(f"deer_leg_{tag}", make_leg, subsurf_levels=1)
        # Clamp any subsurf rounding on the flat hoof sole to exact y = 0.0
        for v in leg_obj.data.vertices:
            if v.co.y < 0.005:
                v.co.y = 0.0
        parts.append((leg_obj, w_leg))

    return parts


def _solve_2bone_ik(dx, dy, upper_len, lower_len, bend_sign):
    """Solve 2-bone leg IK in the XY plane.

    dx, dy: vector from hip/shoulder to fetlock/pastern joint.
    bend_sign: -1 for foreleg knee (bends backward/knee slightly forward? Wait: in +X forward:
      foreleg knee bends backward (-X) in swing -> bend_sign = -1 puts elbow/knee at +X? Let's derive!)
    With angle `a` measured from -Y toward +X:
      knee = (upper * sin(a), -upper * cos(a))
    """
    reach = math.hypot(dx, dy)
    max_r = (upper_len + lower_len) - 1e-4
    min_r = abs(upper_len - lower_len) + 1e-4
    reach = max(min_r, min(max_r, reach))
    base = math.atan2(dx, -dy)
    cos_alpha = max(-1.0, min(1.0, (upper_len * upper_len + reach * reach - lower_len * lower_len) / (2.0 * upper_len * reach)))
    a = base + bend_sign * math.acos(cos_alpha)
    kx = upper_len * math.sin(a)
    ky = -upper_len * math.cos(a)
    b = math.atan2(dx - kx, -(dy - ky))
    return a, b - a


def _deer_pose_from_state(
    joints,
    root_y=0.86,
    root_pitch=0.0,
    root_roll=0.0,
    pelvis_pitch=0.0,
    spine_pitch=0.0,
    spine_yaw=0.0,
    chest_pitch=0.0,
    neck_base_pitch=0.0,
    neck_base_yaw=0.0,
    neck_mid_pitch=0.0,
    neck_mid_yaw=0.0,
    head_pitch=0.0,
    head_yaw=0.0,
    head_roll=0.0,
    jaw_open=0.0,
    ear_l_rot=(0.0, 0.0, 0.0),
    ear_r_rot=(0.0, 0.0, 0.0),
    tail_pitch=0.0,
    tail_yaw=0.0,
    foot_targets=None,
):
    """Build a complete 27-joint pose with exact IK leg solving so hooves stay flat at targets."""
    pose = [[list(j["rest"][0]), list(IDENT_Q), list(ONE_S)] for j in joints]

    # Root: strictly in_place (X=0, Z=0, yaw=0); pitch & roll allowed!
    pose[0] = [[0.0, root_y, 0.0], list(q_euler_zxy(rz=root_pitch, rx=root_roll, ry=0.0)), list(ONE_S)]
    pose[1][1] = list(q_euler_zxy(rz=pelvis_pitch))
    pose[2][1] = list(q_euler_zxy(rz=spine_pitch, ry=spine_yaw))
    pose[3][1] = list(q_euler_zxy(rz=chest_pitch))
    pose[4][1] = list(q_euler_zxy(rz=neck_base_pitch, ry=neck_base_yaw))
    pose[5][1] = list(q_euler_zxy(rz=neck_mid_pitch, ry=neck_mid_yaw))
    pose[6][1] = list(q_euler_zxy(rz=head_pitch, rx=head_roll, ry=head_yaw))
    # Jaw opens downward = negative Z rotation around jaw hinge
    pose[7][1] = list(q_axis("z", -jaw_open))
    pose[8][1] = list(q_euler_zxy(rz=ear_l_rot[0], rx=ear_l_rot[1], ry=ear_l_rot[2]))
    pose[9][1] = list(q_euler_zxy(rz=ear_r_rot[0], rx=ear_r_rot[1], ry=ear_r_rot[2]))
    pose[10][1] = list(q_euler_zxy(rz=tail_pitch, ry=tail_yaw))

    # Evaluate FK for torso to get exact world positions & pitches of shoulder/hip attachments
    world = fk_world_positions(joints, pose)

    if foot_targets is None:
        foot_targets = {}

    # Solve each leg analytically so the hoof sole lands at exact (target_x, target_y) with world_hoof_pitch!
    # Forelegs: upper_rest_dir = (0, -0.38), lower_rest_dir = (0, -0.31), pastern_to_hoof = (0.02, -0.09)
    # Hindlegs: upper_rest_dir = (-0.06, -0.40), lower_rest_dir = (0.06, -0.32), pastern_to_hoof = (0.02, -0.09)
    leg_defs = [
        ("fl", 11, 12, 13, 14, 3, (0.36, 0.0), 0.38, 0.31, 0.0, 0.0, +1.0),
        ("fr", 15, 16, 17, 18, 3, (0.36, 0.0), 0.38, 0.31, 0.0, 0.0, +1.0),
        ("bl", 19, 20, 21, 22, 1, (-0.36, 0.0), math.hypot(-0.06, -0.40), math.hypot(0.06, -0.32),
         math.atan2(-0.06, 0.40), math.atan2(0.06, 0.32), -1.0),
        ("br", 23, 24, 25, 26, 1, (-0.36, 0.0), math.hypot(-0.06, -0.40), math.hypot(0.06, -0.32),
         math.atan2(-0.06, 0.40), math.atan2(0.06, 0.32), -1.0),
    ]

    for tag, ju, jl, jp, jh, j_parent, default_xy, u_len, l_len, u_rest_a, l_rest_a, bend_sign in leg_defs:
        tx, ty, hoof_pitch = foot_targets.get(tag, (default_xy[0], default_xy[1], 0.0))
        hip_pos, _ = world[ju]
        # Parent pitch in XY plane (from world rotation of parent bone)
        p_rot = world[j_parent][1]
        p_fwd = q_rot_vec(p_rot, (1.0, 0.0, 0.0))
        parent_pitch = math.atan2(p_fwd[1], p_fwd[0])

        # Pastern-to-hoof offset rotated by hoof_pitch (we keep pastern nearly vertical or gently angled)
        pastern_world_pitch = hoof_pitch * 0.5
        cp, sp = math.cos(pastern_world_pitch), math.sin(pastern_world_pitch)
        ph_x = 0.02 * cp - (-0.09) * sp
        ph_y = 0.02 * sp + (-0.09) * cp
        # Target fetlock/pastern position
        fx = tx - ph_x
        fy = ty - ph_y
        dx = fx - hip_pos[0]
        dy = fy - hip_pos[1]

        a_world, b_rel_world = _solve_2bone_ik(dx, dy, u_len, l_len, bend_sign)
        # Convert world bone angles to joint-local Z rotations relative to rest bone directions
        # Note: in our Z-rotation convention, rotating (0, -L) by +theta gives (+L*sin(theta), -L*cos(theta))
        u_local = (a_world - u_rest_a) - parent_pitch
        b_world = a_world + b_rel_world
        l_local = (b_world - l_rest_a) - (parent_pitch + u_local + u_rest_a - u_rest_a)
        # Wait: let's compute cumulative Z angle cleanly!
        # Rest bone u has direction u_rest_a. After parent_pitch + u_local, its world direction is parent_pitch + u_local + u_rest_a = a_world.
        # Rest bone l has direction l_rest_a in world. In u's local frame, its rest direction is l_rest_a (since joints have identity rest rotation!).
        # Wait: in our skeleton, ALL rest rotations are identity! So child bone rest vector is fixed in parent space!
        # Let's verify: when u rotates by u_local, l's rest vector (lx, ly) rotates by parent_pitch + u_local.
        # Then l rotates by l_local, so l's world direction becomes (parent_pitch + u_local + l_local) + l_rest_a = b_world!
        l_local = (b_world - l_rest_a) - (parent_pitch + u_local)
        # Similarly, pastern's world rotation is parent_pitch + u_local + l_local + p_local = pastern_world_pitch
        p_local = pastern_world_pitch - (parent_pitch + u_local + l_local)
        # And hoof's world rotation is pastern_world_pitch + h_local = hoof_pitch!
        h_local = hoof_pitch - pastern_world_pitch

        pose[ju][1] = list(q_axis("z", u_local))
        pose[jl][1] = list(q_axis("z", l_local))
        pose[jp][1] = list(q_axis("z", p_local))
        pose[jh][1] = list(q_axis("z", h_local))

    return pose


def sample_deer_idle(joints, t):
    """Alert woodland idle: hooves locked flat at y=0, breathing, neck scan, ear swivels, jaw chew."""
    ph = 2.0 * math.pi * (t / IDLE_DUR)
    breath = math.sin(ph)
    scan = math.sin(ph)
    chew = max(0.0, math.sin(ph * 3.0)) ** 2
    return _deer_pose_from_state(
        joints,
        root_y=0.838 + 0.006 * breath,
        root_pitch=0.01 * math.sin(ph),
        spine_pitch=0.015 * breath,
        neck_base_pitch=-0.04 + 0.03 * math.sin(ph),
        neck_base_yaw=0.14 * scan,
        neck_mid_pitch=0.03 - 0.02 * math.cos(ph),
        neck_mid_yaw=0.12 * scan,
        head_pitch=-0.05 + 0.04 * math.sin(ph + 0.6),
        head_yaw=0.10 * math.sin(ph + 0.4),
        jaw_open=0.12 * chew,
        ear_l_rot=(0.06 * math.sin(ph * 2.0), 0.0, 0.25 * math.sin(ph * 2.0 + 0.5)),
        ear_r_rot=(0.05 * math.cos(ph * 2.0), 0.0, -0.22 * math.sin(ph * 2.0)),
        tail_pitch=0.08 * math.sin(ph * 2.0),
    )


def _walk_foot_xy(phase):
    """Compute root-local (dx, y, hoof_pitch) for one foot at gait phase in [0, 1)."""
    if phase < WALK_STANCE:
        # Stance: linear backward travel at exact -WALK_SPEED, flat on y = 0.0!
        u = phase / WALK_STANCE
        dx = WALK_STRIDE * (0.5 - u)
        return dx, 0.0, 0.0
    u = (phase - WALK_STANCE) / (1.0 - WALK_STANCE)
    # Match stance velocity at takeoff & landing with smooth cubic hermite
    s = smoothstep(u)
    dx = WALK_STRIDE * (-0.5 + s) - WALK_SPEED * WALK_DUR * (1.0 - WALK_STANCE) * u * (1.0 - u) * (1.0 - 2.0 * u)
    lift = 0.115 * (math.sin(math.pi * u) ** 2)
    # Gentle toe roll only during swing (zero at release and landing!)
    hoof_pitch = -0.32 * math.sin(math.pi * u) * math.cos(math.pi * u * 0.85)
    return dx, lift, hoof_pitch


def sample_deer_walk(joints, t):
    """Four-beat lateral-sequence woodland deer walk with contact-preserving flat hooves."""
    base_phase = (t / WALK_DUR) % 1.0
    ph_rad = 2.0 * math.pi * base_phase
    # Lateral sequence: BL (0.0), FL (0.25), BR (0.50), FR (0.75)
    rest_x = {"fl": 0.36, "fr": 0.36, "bl": -0.36, "br": -0.36}
    offsets = {"bl": 0.00, "fl": 0.25, "br": 0.50, "fr": 0.75}
    targets = {}
    for tag, off in offsets.items():
        dx, fy, fp = _walk_foot_xy((base_phase + off) % 1.0)
        targets[tag] = (rest_x[tag] + dx, fy, fp)

    return _deer_pose_from_state(
        joints,
        root_y=0.792 + 0.012 * math.cos(2.0 * ph_rad),
        root_pitch=0.025 * math.sin(2.0 * ph_rad),
        root_roll=0.022 * math.sin(ph_rad),
        pelvis_pitch=0.02 * math.sin(2.0 * ph_rad + 0.4),
        spine_pitch=-0.015 * math.cos(2.0 * ph_rad),
        spine_yaw=0.035 * math.sin(ph_rad),
        chest_pitch=-0.02 * math.sin(2.0 * ph_rad),
        neck_base_pitch=-0.12 - 0.05 * math.sin(2.0 * ph_rad + 0.5),
        neck_mid_pitch=-0.06 + 0.04 * math.sin(2.0 * ph_rad + 0.8),
        head_pitch=0.10 - 0.03 * math.sin(2.0 * ph_rad + 1.0),
        jaw_open=0.02,
        ear_l_rot=(0.04 * math.sin(ph_rad), 0.0, 0.08 * math.cos(ph_rad)),
        ear_r_rot=(-0.04 * math.sin(ph_rad), 0.0, -0.08 * math.cos(ph_rad)),
        tail_pitch=0.10 * math.sin(2.0 * ph_rad),
        tail_yaw=0.08 * math.sin(ph_rad),
        foot_targets=targets,
    )


def sample_deer_drink(joints, t):
    """Lower neck and muzzle to bank water level, sip with articulated jaw, then raise head."""
    # Timeline over 4.4s:
    # 0.0..1.1s: smoothly lower head to water
    # 1.1..3.1s: hold muzzle at water level and sip 3 times with jaw opening/closing
    # 3.1..4.4s: raise head smoothly back to alert stance
    if t < 1.1:
        dip = smootherstep(t / 1.1)
    elif t < 3.1:
        dip = 1.0
    else:
        dip = 1.0 - smootherstep((t - 3.1) / 1.3)

    # Sipping beats during the bottom hold (1.1..3.1s)
    sip_env = smoothstep((t - 1.15) / 0.15) * (1.0 - smoothstep((t - 2.95) / 0.15))
    sip_wave = max(0.0, math.sin(2.0 * math.pi * (t - 1.15) * 1.55))
    jaw_open = 0.03 + 0.28 * sip_env * sip_wave
    # Subtle swallow bob as it lifts
    swallow = smoothstep((t - 3.2) / 0.25) * (1.0 - smoothstep((t - 3.75) / 0.35))

    # Keep all four hooves mathematically locked flat on y = 0.0, front legs strong and braced!
    targets = {
        "fl": (0.39, 0.0, 0.0),
        "fr": (0.35, 0.0, 0.0),
        "bl": (-0.36, 0.0, 0.0),
        "br": (-0.36, 0.0, 0.0),
    }

    return _deer_pose_from_state(
        joints,
        root_y=lerp(0.838, 0.782, dip),
        root_pitch=lerp(0.0, -0.18, dip),
        chest_pitch=lerp(0.0, -0.22, dip),
        neck_base_pitch=lerp(-0.04, -1.20, dip) + 0.04 * sip_env * sip_wave,
        neck_mid_pitch=lerp(0.03, -0.64, dip) - 0.03 * sip_env * sip_wave,
        head_pitch=lerp(-0.05, 0.74, dip) + 0.08 * swallow - 0.06 * sip_env * sip_wave,
        head_yaw=0.08 * math.sin(t * 1.7) * (1.0 - 0.85 * dip),
        jaw_open=jaw_open + 0.08 * swallow,
        ear_l_rot=(lerp(0.0, -0.22, dip), 0.0, lerp(0.0, -0.30, dip) + 0.15 * sip_env * math.sin(t * 4.0)),
        ear_r_rot=(lerp(0.0, -0.22, dip), 0.0, lerp(0.0, 0.30, dip) - 0.15 * sip_env * math.sin(t * 4.0)),
        tail_pitch=0.06 * math.sin(t * 2.5),
        foot_targets=targets,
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


def build_deer(out_dir: Path):
    """Build complete deer master, textures, glTF, packed clip, and standalone named clips."""
    reset_scene()
    out_dir.mkdir(parents=True, exist_ok=True)
    albedo_path, normal_path = generate_deer_textures(out_dir)
    joints = deer_skeleton()
    parts = build_deer_geometry(joints)
    arm_obj = create_blender_armature("deer_armature", joints)
    vertices, triangles = extract_skinned_mesh(parts, joints)
    blend_path, gltf_path = attach_material_and_export("deer", parts, arm_obj, albedo_path, normal_path, out_dir)

    # Generate standalone named clips (60 Hz)
    def sample_clip(fn, dur, loop):
        n = int(round(dur * KEY_RATE))
        frames = [fn(joints, i / KEY_RATE) for i in range(n)]
        if loop:
            frames.append(frames[0])
        else:
            frames.append(fn(joints, dur))
        return frames

    idle_poses = sample_clip(sample_deer_idle, IDLE_DUR, loop=True)
    walk_poses = sample_clip(sample_deer_walk, WALK_DUR, loop=True)
    drink_poses = sample_clip(sample_deer_drink, DRINK_DUR, loop=False)

    _write_thanim(out_dir / "deer_idle.thanim", joints, vertices, triangles, IDLE_DUR, idle_poses)
    _write_thanim(out_dir / "deer_walk.thanim", joints, vertices, triangles, WALK_DUR, walk_poses)
    _write_thanim(out_dir / "deer_drink.thanim", joints, vertices, triangles, DRINK_DUR, drink_poses)

    # Packed timeline: idle [0..2.4], walk [2.4..3.8], drink [3.8..8.2]
    packed_dur = IDLE_DUR + WALK_DUR + DRINK_DUR
    packed_poses = idle_poses[:-1] + walk_poses[:-1] + drink_poses
    _write_thanim(out_dir / "deer.thanim", joints, vertices, triangles, packed_dur, packed_poses)

    # Compute verification metrics (muzzle height during drink, jaw open angle, hoof sole error)
    min_muzzle_y = 999.0
    max_jaw_rad = 0.0
    max_stance_sole_y = 0.0
    for frame in drink_poses:
        w = fk_world_positions(joints, frame)
        # Muzzle tip is at local (+0.28, -0.07, 0) from head joint 6
        h_pos, h_rot = w[6]
        off = q_rot_vec(h_rot, (0.28, -0.07, 0.0))
        min_muzzle_y = min(min_muzzle_y, h_pos[1] + off[1])
        # Jaw rotation magnitude
        jq = frame[7][1]
        ang = 2.0 * math.atan2(abs(jq[2]), abs(jq[3]))
        max_jaw_rad = max(max_jaw_rad, ang)
        for jh in (14, 18, 22, 26):
            max_stance_sole_y = max(max_stance_sole_y, abs(w[jh][0][1]))

    return {
        "species": "Woodland roe/fallow deer buck",
        "joints": len(joints),
        "vertices": len(vertices),
        "triangles": len(triangles),
        "blend": blend_path.name,
        "gltf": gltf_path.name,
        "albedo": albedo_path.name,
        "normal": normal_path.name,
        "drink_min_muzzle_y_m": round(min_muzzle_y, 4),
        "drink_max_jaw_deg": round(math.degrees(max_jaw_rad), 2),
        "drink_max_hoof_y_err_m": round(max_stance_sole_y, 5),
        "clips": {
            "idle": {"file": "deer_idle.thanim", "start_s": 0.0, "duration_s": IDLE_DUR},
            "walk": {"file": "deer_walk.thanim", "start_s": IDLE_DUR, "duration_s": WALK_DUR, "stride_m": WALK_STRIDE},
            "drink": {"file": "deer_drink.thanim", "start_s": IDLE_DUR + WALK_DUR, "duration_s": DRINK_DUR},
        },
    }
