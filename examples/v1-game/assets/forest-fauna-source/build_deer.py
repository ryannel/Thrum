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
    reset_scene,
    smooth_part_weights,
    smootherstep,
    smoothstep,
    write_png_rgba,
)

KEY_RATE = 60
IDLE_DUR = 2.4
WALK_DUR = 1.4
DRINK_DUR = 4.4
AUDITION_DUR = 8.6
WALK_STANCE = 0.68
WALK_STRIDE = 0.46
WALK_SPEED = WALK_STRIDE / (WALK_STANCE * WALK_DUR)  # 0.483193 m/s exact stance-matched speed

# Side-projection UV bounds for the unified voxel-remeshed deer body (u in [0.02..0.76], v in [0.03..0.97])
BODY_X_MIN, BODY_X_MAX = -0.62, 0.98
BODY_Y_MIN, BODY_Y_MAX = 0.00, 1.42
BODY_U_MIN, BODY_U_MAX = 0.02, 0.76
BODY_V_MIN, BODY_V_MAX = 0.03, 0.97


def _body_uv(co, _normal):
    u = BODY_U_MIN + (BODY_U_MAX - BODY_U_MIN) * max(0.0, min(1.0, (co.x - BODY_X_MIN) / (BODY_X_MAX - BODY_X_MIN)))
    v = BODY_V_MAX - (BODY_V_MAX - BODY_V_MIN) * max(0.0, min(1.0, (co.y - BODY_Y_MIN) / (BODY_Y_MAX - BODY_Y_MIN)))
    return (u, v)


def generate_deer_textures(out_dir: Path):
    """Generate deterministic 1024x1024 sRGB isotropic fur coat albedo and linear tangent-space normal map."""
    size = 1024
    y_idx, x_idx = np.mgrid[0:size, 0:size].astype(np.float32)
    u = x_idx / size
    v = y_idx / size  # wgpu/glTF top-left UV origin: v=0 top row, v=1 bottom row

    # Soft isotropic multi-octave organic fur mottling (no vertical planar stripes across the spine!)
    grain1 = np.sin(u * 135.0 + v * 115.0 + np.sin(v * 35.0) * 1.2) * 0.5 + 0.5
    grain2 = np.sin(u * 95.0 - v * 140.0 + np.cos(u * 42.0) * 1.3) * 0.5 + 0.5
    grain3 = np.sin(u * 52.0 + v * 68.0) * 0.5 + 0.5
    fur = 0.45 * grain1 + 0.35 * grain2 + 0.20 * grain3
    dapple = np.sin(u * 32.0 + 0.6) * np.cos(v * 28.0 - 0.5) * 0.5 + 0.5

    r = np.full((size, size), 0.54, dtype=np.float32)
    g = np.full((size, size), 0.33, dtype=np.float32)
    b = np.full((size, size), 0.18, dtype=np.float32)

    # Region A [u < 0.78]: Unified deer body mapped directly to anatomical rest (x, y)
    wx = BODY_X_MIN + (BODY_X_MAX - BODY_X_MIN) * np.clip((u - BODY_U_MIN) / (BODY_U_MAX - BODY_U_MIN), 0.0, 1.0)
    wy = BODY_Y_MIN + (BODY_Y_MAX - BODY_Y_MIN) * np.clip((BODY_V_MAX - v) / (BODY_V_MAX - BODY_V_MIN), 0.0, 1.0)

    # Base warm woodland russet-fawn summer coat
    cr = 0.54 + 0.055 * fur + 0.035 * dapple
    cg = 0.33 + 0.040 * fur + 0.022 * dapple
    cb = 0.18 + 0.025 * fur + 0.014 * dapple

    # Dorsal dark umber eel-stripe along spine, withers, and neck crest
    spine_y = np.where(
        wx < 0.36,
        0.955 + 0.035 * np.exp(-((wx - 0.26) / 0.14) ** 2),
        0.96 + 0.92 * np.clip(wx - 0.36, 0.0, 0.35),
    )
    dorsal = np.clip((wy - (spine_y - 0.09)) / 0.11, 0.0, 1.0) * (wx < 0.74).astype(np.float32)
    cr = cr * (1.0 - 0.50 * dorsal) + (0.24 + 0.03 * fur) * (0.50 * dorsal)
    cg = cg * (1.0 - 0.50 * dorsal) + (0.15 + 0.02 * fur) * (0.50 * dorsal)
    cb = cb * (1.0 - 0.50 * dorsal) + (0.09 + 0.02 * fur) * (0.50 * dorsal)

    # Creamy-white underbelly (strictly between hindlegs and forelegs)
    belly_line = 0.670 + 0.025 * np.sin((wx + 0.2) * 3.5)
    belly = (
        np.clip((belly_line - wy) / 0.075, 0.0, 1.0)
        * np.clip((wx + 0.28) / 0.14, 0.0, 1.0)
        * np.clip((0.22 - wx) / 0.10, 0.0, 1.0)
        * (wy > 0.56).astype(np.float32)
    )
    cr = cr * (1.0 - belly) + (0.85 + 0.03 * fur) * belly
    cg = cg * (1.0 - belly) + (0.77 + 0.03 * fur) * belly
    cb = cb * (1.0 - belly) + (0.63 + 0.03 * fur) * belly

    # Soft pale throat latch (confined to lower neck throat, never on the snout!)
    throat_x = 0.46 + 0.50 * np.clip(wy - 0.80, 0.0, 0.36)
    throat = (
        np.clip((wx - (throat_x - 0.01)) / 0.07, 0.0, 1.0)
        * np.clip((wy - 0.80) / 0.07, 0.0, 1.0)
        * np.clip((1.16 - wy) / 0.06, 0.0, 1.0)
        * np.clip((0.72 - wx) / 0.06, 0.0, 1.0)
    )
    cr = cr * (1.0 - 0.65 * throat) + (0.83 + 0.03 * fur) * (0.65 * throat)
    cg = cg * (1.0 - 0.65 * throat) + (0.76 + 0.03 * fur) * (0.65 * throat)
    cb = cb * (1.0 - 0.65 * throat) + (0.64 + 0.02 * fur) * (0.65 * throat)

    # Crisp white rump mirror patch
    rump = (
        np.clip((-0.44 - wx) / 0.09, 0.0, 1.0)
        * np.clip((wy - 0.70) / 0.08, 0.0, 1.0)
        * np.clip((0.94 - wy) / 0.07, 0.0, 1.0)
    )
    cr = cr * (1.0 - rump) + (0.91 + 0.02 * fur) * rump
    cg = cg * (1.0 - rump) + (0.87 + 0.02 * fur) * rump
    cb = cb * (1.0 - rump) + (0.79 + 0.02 * fur) * rump

    # Subtle darker tawny lower legs & dark espresso cloven hooves
    lower_leg = np.clip((0.46 - wy) / 0.28, 0.0, 1.0)
    cr = cr * (1.0 - 0.25 * lower_leg) + (0.39 + 0.03 * fur) * (0.25 * lower_leg)
    cg = cg * (1.0 - 0.25 * lower_leg) + (0.25 + 0.02 * fur) * (0.25 * lower_leg)
    cb = cb * (1.0 - 0.25 * lower_leg) + (0.15 + 0.02 * fur) * (0.25 * lower_leg)

    hoof = np.clip((0.078 - wy) / 0.024, 0.0, 1.0)
    cr = cr * (1.0 - hoof) + (0.10 + 0.02 * fur) * hoof
    cg = cg * (1.0 - hoof) + (0.08 + 0.02 * fur) * hoof
    cb = cb * (1.0 - hoof) + (0.07 + 0.02 * fur) * hoof

    # Pale muzzle ring + dark wet nose leather + dark orbital ring
    nose_ring = np.exp(-(((wx - 0.855) / 0.045) ** 2 + ((wy - 1.20) / 0.055) ** 2))
    cr = cr * (1.0 - 0.42 * nose_ring) + 0.78 * (0.42 * nose_ring)
    cg = cg * (1.0 - 0.42 * nose_ring) + 0.70 * (0.42 * nose_ring)
    cb = cb * (1.0 - 0.42 * nose_ring) + 0.59 * (0.42 * nose_ring)

    nose_tip = np.clip((wx - 0.885) / 0.032, 0.0, 1.0) * (wy > 1.15).astype(np.float32)
    cr = cr * (1.0 - nose_tip) + 0.08 * nose_tip
    cg = cg * (1.0 - nose_tip) + 0.07 * nose_tip
    cb = cb * (1.0 - nose_tip) + 0.07 * nose_tip

    eye_ring = np.exp(-(((wx - 0.735) / 0.032) ** 2 + ((wy - 1.265) / 0.028) ** 2)) * 0.45
    cr = cr * (1.0 - eye_ring) + 0.14 * eye_ring
    cg = cg * (1.0 - eye_ring) + 0.11 * eye_ring
    cb = cb * (1.0 - eye_ring) + 0.09 * eye_ring

    m_body = u < 0.78
    r[m_body], g[m_body], b[m_body] = cr[m_body], cg[m_body], cb[m_body]

    # Region B [0.78..0.86]: Antlers (dark pearled base at low v -> warm ivory-tan tips at high v)
    m_ant = (u >= 0.78) & (u < 0.86)
    ridge = np.sin(u * 290.0) * 0.035
    r[m_ant] = (0.42 + 0.36 * v + ridge)[m_ant]
    g[m_ant] = (0.35 + 0.35 * v + ridge)[m_ant]
    b[m_ant] = (0.26 + 0.31 * v + ridge)[m_ant]

    # Region C [0.86..0.91]: Tail (cream-white underside at low v, dark umber dorsal at high v)
    m_tail = (u >= 0.86) & (u < 0.91)
    tt = np.clip((v - 0.50) / 0.22, 0.0, 1.0)
    r[m_tail] = ((0.91 + 0.02 * fur) * (1.0 - tt) + (0.28 + 0.03 * fur) * tt)[m_tail]
    g[m_tail] = ((0.87 + 0.02 * fur) * (1.0 - tt) + (0.18 + 0.02 * fur) * tt)[m_tail]
    b[m_tail] = ((0.79 + 0.02 * fur) * (1.0 - tt) + (0.11 + 0.02 * fur) * tt)[m_tail]

    # Region D [0.91..0.96]: Seated Lower Jaw (v < 0.35 dark oral interior, 0.35..0.75 fawn cheek/lip, v > 0.75 pale chin)
    m_jaw = (u >= 0.91) & (u < 0.96)
    oral_t = np.clip((v - 0.32) / 0.10, 0.0, 1.0)
    chin_t = np.clip((v - 0.74) / 0.12, 0.0, 1.0)
    jr = (0.14 * (1.0 - oral_t) + (0.54 + 0.04 * fur) * oral_t) * (1.0 - chin_t) + 0.78 * chin_t
    jg = (0.09 * (1.0 - oral_t) + (0.34 + 0.03 * fur) * oral_t) * (1.0 - chin_t) + 0.71 * chin_t
    jb = (0.09 * (1.0 - oral_t) + (0.19 + 0.02 * fur) * oral_t) * (1.0 - chin_t) + 0.60 * chin_t
    r[m_jaw], g[m_jaw], b[m_jaw] = jr[m_jaw], jg[m_jaw], jb[m_jaw]

    # Region E [0.96..1.00]: Glossy dark eyes (v < 0.42) & inner/outer ears (v >= 0.42)
    m_det = u >= 0.96
    et = np.clip((v - 0.44) / 0.08, 0.0, 1.0)
    ear_outer = np.clip((v - 0.74) / 0.10, 0.0, 1.0)
    er = (0.76 + 0.04 * fur) * (1.0 - ear_outer) + (0.46 + 0.04 * fur) * ear_outer
    eg = (0.64 + 0.04 * fur) * (1.0 - ear_outer) + (0.28 + 0.03 * fur) * ear_outer
    eb = (0.54 + 0.03 * fur) * (1.0 - ear_outer) + (0.16 + 0.02 * fur) * ear_outer
    r[m_det] = (0.06 * (1.0 - et) + er * et)[m_det]
    g[m_det] = (0.05 * (1.0 - et) + eg * et)[m_det]
    b[m_det] = (0.05 * (1.0 - et) + eb * et)[m_det]

    rgba = np.zeros((size, size, 4), dtype=np.uint8)
    rgba[..., 0] = np.clip(r * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 1] = np.clip(g * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 2] = np.clip(b * 255.0, 0, 255).astype(np.uint8)
    rgba[..., 3] = 255
    albedo_path = out_dir / "deer_coat.png"
    write_png_rgba(albedo_path, rgba)

    height = 0.45 * grain1 + 0.35 * grain2 + 0.20 * grain3
    dh_dx = np.roll(height, -1, axis=1) - np.roll(height, 1, axis=1)
    dh_dy = np.roll(height, -1, axis=0) - np.roll(height, 1, axis=0)
    strength = 0.32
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
    """29-joint parent-first Y-up woodland deer skeleton with 3-segment hindlegs, flat-sole hooves, and seated jaw."""
    joints = []

    def add(name, parent, offset):
        idx = len(joints)
        joints.append({"name": name, "parent": parent, "rest": [list(offset), list(IDENT_Q), list(ONE_S)]})
        return idx

    add("root", None, (0.0, 0.86, 0.0))                 # 0
    add("pelvis", 0, (-0.28, 0.0, 0.0))                 # 1  world (-0.28, 0.86, 0)
    add("spine", 1, (0.30, 0.0, 0.0))                   # 2  world ( 0.02, 0.86, 0)
    add("chest", 2, (0.28, -0.01, 0.0))                 # 3  world ( 0.30, 0.85, 0)
    add("neck_base", 3, (0.13, 0.03, 0.0))              # 4  world ( 0.43, 0.88, 0)
    add("neck_mid", 4, (0.15, 0.22, 0.0))               # 5  world ( 0.58, 1.10, 0)
    add("head", 5, (0.13, 0.20, 0.0))                   # 6  world ( 0.71, 1.30, 0)
    add("jaw", 6, (0.03, -0.085, 0.0))                  # 7  world ( 0.74, 1.215, 0) recessed TMJ inside cheek!
    add("ear_l", 6, (-0.02, 0.06, -0.055))              # 8
    add("ear_r", 6, (-0.02, 0.06, 0.055))               # 9
    add("tail", 1, (-0.26, 0.02, 0.0))                  # 10 world (-0.54, 0.88, 0)

    for tag, z in (("fl", -0.105), ("fr", 0.105)):
        u = add(f"leg_{tag}_upper", 3, (0.04, -0.09, z))      # 11 / 15
        l = add(f"leg_{tag}_lower", u, (0.0, -0.37, 0.0))     # 12 / 16
        p = add(f"leg_{tag}_pastern", l, (0.0, -0.30, 0.0))   # 13 / 17
        add(f"leg_{tag}_hoof", p, (0.02, -0.09, 0.0))         # 14 / 18

    for tag, z in (("bl", -0.110), ("br", 0.110)):
        h = add(f"leg_{tag}_hip", 1, (-0.10, -0.04, z))       # 19 / 24
        st = add(f"leg_{tag}_stifle", h, (0.05, -0.19, 0.0))  # 20 / 25
        hk = add(f"leg_{tag}_hock", st, (-0.13, -0.22, 0.0))  # 21 / 26
        p = add(f"leg_{tag}_pastern", hk, (0.08, -0.32, 0.0)) # 22 / 27
        add(f"leg_{tag}_hoof", p, (0.02, -0.09, 0.0))         # 23 / 28

    assert len(joints) == 29
    return joints


def _organic_ring(cx, cy, cz, rx_top, rx_bot, rz, n_sides=16, pitch=0.0):
    pts = []
    cp, sp = math.cos(pitch), math.sin(pitch)
    for j in range(n_sides):
        a = 2.0 * math.pi * j / n_sides
        ca, sa = math.cos(a), math.sin(a)
        ry = rx_top if sa >= 0.0 else rx_bot
        ly = ry * sa
        lz = rz * ca
        pts.append((cx - ly * sp, cy + ly * cp, cz + lz))
    return pts


def _add_limb_tube(bm, uv, stations, z0, n_sides=12):
    rings = []
    for y, x, rx, rz in stations:
        ring = []
        for j in range(n_sides):
            a = 2.0 * math.pi * j / n_sides
            ring.append((x + rx * math.cos(a), y, z0 + rz * math.sin(a)))
        rings.append(ring)
    add_loft_to_bm(bm, rings, uv, (0.0, 1.0), (0.0, 1.0), cap_start=True, cap_end=True, flip=True)


def build_deer_geometry(joints):
    """Build voxel-remeshed anatomical deer body with Laplacian-smoothed weights + seated jaw, eyes, ears, antlers, tail."""
    parts = []

    def make_unified_body(bm, uv):
        torso_profile = [
            (-0.56, 0.85, 0.045, 0.055, 0.055, -0.15),
            (-0.50, 0.86, 0.115, 0.130, 0.120, -0.10),
            (-0.38, 0.86, 0.145, 0.165, 0.142, -0.04),
            (-0.22, 0.84, 0.135, 0.150, 0.132, 0.00),
            (-0.04, 0.82, 0.132, 0.152, 0.130, 0.02),
            (0.14, 0.81, 0.158, 0.185, 0.140, 0.04),
            (0.28, 0.82, 0.175, 0.195, 0.138, 0.08),
            (0.40, 0.83, 0.145, 0.160, 0.118, 0.22),
            (0.47, 0.87, 0.095, 0.105, 0.085, 0.42),
        ]
        rings = [_organic_ring(x, cy, 0.0, rt, rb, rz, 18, pt) for x, cy, rt, rb, rz, pt in torso_profile]
        add_loft_to_bm(bm, rings, uv, (0.0, 1.0), (0.0, 1.0), cap_start=True, cap_end=True)

        add_ellipsoid_to_bm(bm, (0.31, 0.94, 0.0), (0.14, 0.065, 0.085), rot_z=0.18)
        add_ellipsoid_to_bm(bm, (0.39, 0.74, 0.0), (0.12, 0.095, 0.105), rot_z=0.35)

        neck_profile = [
            (0.36, 0.84, 0.115, 0.125, 0.100, 0.45),
            (0.44, 0.92, 0.095, 0.102, 0.082, 0.56),
            (0.52, 1.03, 0.080, 0.085, 0.068, 0.62),
            (0.60, 1.15, 0.070, 0.072, 0.060, 0.66),
            (0.66, 1.24, 0.064, 0.064, 0.056, 0.58),
        ]
        nrings = [_organic_ring(x, cy, 0.0, rt, rb, rz, 16, pt) for x, cy, rt, rb, rz, pt in neck_profile]
        add_loft_to_bm(bm, nrings, uv, (0.0, 1.0), (0.0, 1.0), cap_start=True, cap_end=True)

        # Upper cranium, cheeks, and upper snout/muzzle (flat lower lip plane where seated deer_jaw meets!)
        head_profile = [
            (0.60, 1.24, 0.060, 0.058, 0.056, 0.12),
            (0.66, 1.26, 0.072, 0.072, 0.068, 0.04),
            (0.73, 1.258, 0.064, 0.062, 0.064, -0.06),
            (0.80, 1.238, 0.044, 0.032, 0.044, -0.14),
            (0.87, 1.216, 0.034, 0.022, 0.035, -0.16),
            (0.925, 1.202, 0.025, 0.017, 0.028, -0.16),
            (0.945, 1.198, 0.013, 0.010, 0.016, -0.16),
        ]
        hrings = [_organic_ring(x, cy, 0.0, rt, rb, rz, 16, pt) for x, cy, rt, rb, rz, pt in head_profile]
        add_loft_to_bm(bm, hrings, uv, (0.0, 1.0), (0.0, 1.0), cap_start=True, cap_end=True)

        for s in (-1.0, 1.0):
            add_ellipsoid_to_bm(bm, (0.725, 1.292, s * 0.046), (0.038, 0.022, 0.024), rot_z=-0.12)
            # Full cheeks covering the recessed jaw hinge back at x = 0.69..0.79
            add_ellipsoid_to_bm(bm, (0.720, 1.212, s * 0.044), (0.058, 0.036, 0.026), rot_z=-0.18)

        for s in (-1.0, 1.0):
            z0 = s * 0.105
            add_ellipsoid_to_bm(bm, (0.31, 0.82, s * 0.102), (0.105, 0.135, 0.058), rot_z=0.22)
            add_ellipsoid_to_bm(bm, (0.33, 0.67, s * 0.105), (0.068, 0.105, 0.046), rot_z=-0.10)
            fl_stations = [
                (0.76, 0.335, 0.066, 0.050),
                (0.62, 0.330, 0.050, 0.042),
                (0.49, 0.338, 0.036, 0.032),
                (0.39, 0.340, 0.031, 0.028),
                (0.26, 0.338, 0.021, 0.020),
                (0.13, 0.338, 0.021, 0.020),
                (0.09, 0.340, 0.025, 0.023),
                (0.045, 0.352, 0.021, 0.020),
                (0.018, 0.362, 0.028, 0.024),
                (0.000, 0.365, 0.026, 0.022),
            ]
            _add_limb_tube(bm, uv, fl_stations, z0, n_sides=12)

        for s in (-1.0, 1.0):
            z0 = s * 0.110
            add_ellipsoid_to_bm(bm, (-0.37, 0.81, s * 0.105), (0.135, 0.135, 0.068), rot_z=-0.18)
            add_ellipsoid_to_bm(bm, (-0.34, 0.66, s * 0.110), (0.092, 0.115, 0.056), rot_z=0.25)
            bl_stations = [
                (0.80, -0.375, 0.088, 0.060),
                (0.64, -0.332, 0.064, 0.048),
                (0.52, -0.395, 0.045, 0.036),
                (0.41, -0.460, 0.034, 0.028),
                (0.28, -0.422, 0.023, 0.021),
                (0.14, -0.390, 0.021, 0.020),
                (0.09, -0.380, 0.025, 0.023),
                (0.045, -0.368, 0.021, 0.020),
                (0.018, -0.358, 0.028, 0.024),
                (0.000, -0.355, 0.026, 0.022),
            ]
            _add_limb_tube(bm, uv, bl_stations, z0, n_sides=12)

    def w_unified_body_raw(pos):
        """Globally continuous C1 bone weights with ZERO hard spatial cutoffs (followed by Laplacian smoothing)."""
        x, y, z = pos
        az = abs(z)

        # A. Continuous spine -> neck -> head weights: neck_base blends ONLY near its pivot (x >= 0.32, tiny lever arm!)
        neck_height_mask = max(0.0, min(1.0, (y - 0.78) / 0.14))
        neck_x_mask = max(0.0, min(1.0, (x - 0.32) / 0.14))
        neck_arc = max(0.0, min(1.0, ((x - 0.34) * 0.62 + (y - 0.88) * 0.78) / 0.52)) * neck_height_mask * neck_x_mask
        if x < 0.02:
            t = max(0.0, min(1.0, (x + 0.26) / 0.28))
            w_core = [(1, 1.0 - t), (2, t)]
        elif neck_arc <= 0.001:
            t = max(0.0, min(1.0, (x - 0.02) / 0.24))
            w_core = [(2, 1.0 - t), (3, t)]
        elif neck_arc < 0.42:
            t = neck_arc / 0.42
            w_core = [(3, 1.0 - t), (4, t)]
        elif neck_arc < 0.76:
            t = (neck_arc - 0.42) / 0.34
            w_core = [(4, 1.0 - t), (5, t)]
        else:
            t = min(1.0, (neck_arc - 0.76) / 0.20)
            w_core = [(5, 1.0 - t), (6, t)]

        # B. Smooth foreleg mask (strictly 0 on brisket/chest where y >= 0.74 or x <= 0.18 or |z| <= 0.042!)
        m_fore = (
            smoothstep((0.74 - y) / 0.16)
            * smoothstep((x - 0.18) / 0.11)
            * smoothstep((az - 0.042) / 0.042)
        )
        # C. Smooth hindleg mask (strictly 0 on belly/loin where y >= 0.76 or x >= -0.18 or |z| <= 0.042!)
        m_hind = (
            smoothstep((0.76 - y) / 0.16)
            * smoothstep((-0.18 - x) / 0.11)
            * smoothstep((az - 0.042) / 0.042)
        )
        m_sum = m_fore + m_hind
        if m_sum > 1.0:
            m_fore /= m_sum
            m_hind /= m_sum
        m_core = max(0.0, 1.0 - m_fore - m_hind)

        acc = {}
        for ji, w in w_core:
            acc[ji] = acc.get(ji, 0.0) + m_core * w

        if m_fore > 1e-5:
            j_u, j_l, j_p, j_h = (11, 12, 13, 14) if z < 0.0 else (15, 16, 17, 18)
            if y < 0.045:
                wf = [(j_h, 1.0)]
            elif y < 0.11:
                t = (y - 0.045) / 0.065
                wf = [(j_h, 1.0 - t), (j_p, t)]
            elif y < 0.15:
                t = (y - 0.11) / 0.04
                wf = [(j_p, 1.0 - t), (j_l, t)]
            elif y < 0.35:
                wf = [(j_l, 1.0)]
            elif y < 0.43:
                t = (y - 0.35) / 0.08
                wf = [(j_l, 1.0 - t), (j_u, t)]
            else:
                wf = [(j_u, 1.0)]
            for ji, w in wf:
                acc[ji] = acc.get(ji, 0.0) + m_fore * w

        if m_hind > 1e-5:
            j_hip, j_st, j_hk, j_p, j_h = (19, 20, 21, 22, 23) if z < 0.0 else (24, 25, 26, 27, 28)
            if y < 0.045:
                wh = [(j_h, 1.0)]
            elif y < 0.11:
                t = (y - 0.045) / 0.065
                wh = [(j_h, 1.0 - t), (j_p, t)]
            elif y < 0.15:
                t = (y - 0.11) / 0.04
                wh = [(j_p, 1.0 - t), (j_hk, t)]
            elif y < 0.37:
                wh = [(j_hk, 1.0)]
            elif y < 0.45:
                t = (y - 0.37) / 0.08
                wh = [(j_hk, 1.0 - t), (j_st, t)]
            elif y < 0.59:
                wh = [(j_st, 1.0)]
            else:
                t = min(1.0, (y - 0.59) / 0.12)
                wh = [(j_st, 1.0 - t), (j_hip, t)]
            for ji, w in wh:
                acc[ji] = acc.get(ji, 0.0) + m_hind * w

        return list(acc.items())

    body_obj = build_remeshed_object(
        "deer_body",
        make_unified_body,
        _body_uv,
        voxel_size=0.0115,
        smooth_iters=5,
        smooth_factor=0.45,
        decimate_ratio=0.34,
    )
    for v in body_obj.data.vertices:
        if v.co.y < 0.0:
            v.co.y = 0.0
    w_unified_body = smooth_part_weights(
        body_obj, w_unified_body_raw, iterations=18, blend=0.60, pin_fn=lambda p: p[1] < 0.44
    )
    parts.append((body_obj, w_unified_body))

    # 2. Seated Anatomical Lower Jaw (flush with upper lip at rest, tucked deeply inside cheeks at TMJ!)
    def make_jaw(bm, uv):
        jaw_profile = [
            (0.715, 1.216, 0.022, 0.024, 0.036, -0.10),  # rear ramus tucked inside cheeks (no gap!)
            (0.765, 1.206, 0.020, 0.022, 0.033, -0.14),  # mid cheek overlap
            (0.825, 1.196, 0.017, 0.019, 0.028, -0.16),  # lower jaw body
            (0.885, 1.186, 0.014, 0.016, 0.023, -0.16),  # chin
            (0.928, 1.182, 0.009, 0.010, 0.015, -0.16),  # lower lip flush under nose
        ]
        rings = [_organic_ring(x, cy, 0.0, rt, rb, rz, 12, pt) for x, cy, rt, rb, rz, pt in jaw_profile]
        n_rings, n_sides = len(rings), len(rings[0])
        vrings = [[bm.verts.new(Vector(p)) for p in r] for r in rings]
        for k in range(n_rings - 1):
            u0 = lerp(0.915, 0.955, k / (n_rings - 1))
            u1 = lerp(0.915, 0.955, (k + 1) / (n_rings - 1))
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                sa0 = math.sin(2.0 * math.pi * j / n_sides)
                sa1 = math.sin(2.0 * math.pi * jn / n_sides)
                # Top surface (sa > 0.3) maps to dark oral interior (v < 0.30); sides to fawn (0.55); chin to pale (0.85)
                v0 = lerp(0.85, 0.18, 0.5 * (sa0 + 1.0))
                v1 = lerp(0.85, 0.18, 0.5 * (sa1 + 1.0))
                f = bm.faces.new((vrings[k][j], vrings[k][jn], vrings[k + 1][jn], vrings[k + 1][j]))
                f.smooth = True
                for lp, uvc in zip(f.loops, ((u0, v0), (u0, v1), (u1, v1), (u1, v0))):
                    lp[uv].uv = uvc
        for end_idx, flip in ((0, True), (n_rings - 1, False)):
            c = sum((Vector(p) for p in rings[end_idx]), Vector((0, 0, 0))) / n_sides
            vc = bm.verts.new(c)
            for j in range(n_sides):
                jn = (j + 1) % n_sides
                tri = (vc, vrings[end_idx][j], vrings[end_idx][jn]) if flip else (vc, vrings[end_idx][jn], vrings[end_idx][j])
                f = bm.faces.new(tri)
                f.smooth = True
                for lp in f.loops:
                    lp[uv].uv = (0.935, 0.55)

    def w_jaw(pos):
        t = smoothstep((pos[0] - 0.720) / 0.055)
        return [(6, 1.0 - t), (7, t)]

    parts.append((build_part_object("deer_jaw", make_jaw, subsurf_levels=1), w_jaw))

    # 3. Recessed Glossy Dark Eyes (joint 6)
    def make_eyes(bm, uv):
        for s in (-1.0, 1.0):
            ret = bmesh.ops.create_uvsphere(bm, u_segments=10, v_segments=8, radius=0.0155)
            for v in ret["verts"]:
                v.co.x += 0.735
                v.co.y += 1.264
                v.co.z += s * 0.052
            for f in bm.faces:
                if all(v in ret["verts"] for v in f.verts):
                    f.smooth = True
                    for lp in f.loops:
                        lp[uv].uv = (0.975, 0.20)

    parts.append((build_part_object("deer_eyes", make_eyes, subsurf_levels=0), lambda _p: [(6, 1.0)]))

    # 4. Organic Cupped Ears (joints 8 and 9)
    for tag, s, j_idx in (("l", -1.0, 8), ("r", 1.0, 9)):
        def make_ear(bm, uv, side=s):
            profile = [
                (0.00, 0.000, 0.000, 0.016, 0.018),
                (0.04, -0.006, 0.008, 0.026, 0.022),
                (0.09, -0.004, 0.010, 0.028, 0.016),
                (0.14, 0.002, 0.005, 0.018, 0.010),
                (0.175, 0.008, 0.000, 0.005, 0.004),
            ]
            rings = []
            for d, dx, cup, w, th in profile:
                cx = 0.648 + dx - 0.16 * d
                cy = 1.305 + 0.72 * d
                cz = side * (0.048 + 0.56 * d)
                ring = []
                for j in range(10):
                    a = 2.0 * math.pi * j / 10
                    ca, sa = math.cos(a), math.sin(a)
                    px = cx + th * sa + cup * (1.0 - ca * ca)
                    py = cy + w * 0.32 * ca
                    pz = cz + side * w * 0.72 * ca
                    ring.append((px, py, pz))
                rings.append(ring)
            add_loft_to_bm(bm, rings, uv, (0.968, 0.995), (0.55, 0.92), cap_start=True, cap_end=True)

        parts.append((build_part_object(f"deer_ear_{tag}", make_ear, subsurf_levels=1), lambda _p, ji=j_idx: [(ji, 1.0)]))

    # 5. Branching Organic 3-Point Antlers (joint 6)
    def make_antlers(bm, uv):
        def add_tine(pts_r):
            rings = []
            for idx, (pt, rad) in enumerate(pts_r):
                p = Vector(pt)
                if idx == 0:
                    tang = (Vector(pts_r[1][0]) - p).normalized()
                elif idx == len(pts_r) - 1:
                    tang = (p - Vector(pts_r[idx - 1][0])).normalized()
                else:
                    tang = (Vector(pts_r[idx + 1][0]) - Vector(pts_r[idx - 1][0])).normalized()
                ref = Vector((1, 0, 0)) if abs(tang.x) < 0.85 else Vector((0, 1, 0))
                b1 = tang.cross(ref).normalized()
                b2 = tang.cross(b1).normalized()
                ring = []
                for j in range(8):
                    a = 2.0 * math.pi * j / 8
                    v = p + (b1 * math.cos(a) + b2 * math.sin(a)) * rad
                    ring.append((v.x, v.y, v.z))
                rings.append(ring)
            add_loft_to_bm(bm, rings, uv, (0.79, 0.85), (0.04, 0.96), cap_start=True, cap_end=True)

        for s in (-1.0, 1.0):
            add_tine([
                ((0.672, 1.310, s * 0.036), 0.015),
                ((0.652, 1.375, s * 0.068), 0.0115),
                ((0.630, 1.445, s * 0.118), 0.0095),
                ((0.648, 1.515, s * 0.146), 0.0072),
                ((0.688, 1.555, s * 0.142), 0.0030),
            ])
            add_tine([
                ((0.652, 1.375, s * 0.068), 0.0085),
                ((0.708, 1.408, s * 0.072), 0.0062),
                ((0.742, 1.445, s * 0.064), 0.0028),
            ])
            add_tine([
                ((0.630, 1.445, s * 0.118), 0.0080),
                ((0.592, 1.498, s * 0.142), 0.0058),
                ((0.568, 1.540, s * 0.138), 0.0026),
            ])

    parts.append((build_part_object("deer_antlers", make_antlers, subsurf_levels=1), lambda _p: [(6, 1.0)]))

    # 6. Organic Tail (joint 10)
    def make_tail(bm, uv):
        profile = [
            (-0.525, 0.878, 0.036, 0.032, 0.036, 0.30),
            (-0.565, 0.835, 0.026, 0.028, 0.030, 0.72),
            (-0.588, 0.768, 0.016, 0.018, 0.020, 1.15),
            (-0.594, 0.715, 0.007, 0.008, 0.008, 1.35),
        ]
        rings = [_organic_ring(x, cy, 0.0, rt, rb, rz, 10, pt) for x, cy, rt, rb, rz, pt in profile]
        add_loft_to_bm(bm, rings, uv, (0.868, 0.902), (0.12, 0.88), cap_start=True, cap_end=True)

    def w_tail(pos):
        t = smoothstep((-0.525 - pos[0]) / 0.045)
        return [(1, 1.0 - t), (10, t)]

    parts.append((build_part_object("deer_tail", make_tail, subsurf_levels=1), w_tail))

    return parts


def _solve_2bone_ik(dx, dy, l1, l2, bend_sign):
    dist = math.hypot(dx, dy)
    max_d = (l1 + l2) - 1e-4
    min_d = abs(l1 - l2) + 1e-4
    dist = max(min_d, min(max_d, dist))
    cos_a = max(-1.0, min(1.0, (l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)))
    cos_b = max(-1.0, min(1.0, (l1 * l1 + l2 * l2 - dist * dist) / (2.0 * l1 * l2)))
    base = math.atan2(dx, -dy)
    a_world = base + bend_sign * math.acos(cos_a)
    b_rel = -bend_sign * (math.pi - math.acos(cos_b))
    return a_world, b_rel


def _deer_pose_from_state(
    joints,
    root_y=0.848,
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
    """Build a complete 29-joint pose with exact IK leg solving (2-bone forelegs, 3-segment hindlegs)."""
    pose = [[list(j["rest"][0]), list(IDENT_Q), list(ONE_S)] for j in joints]

    pose[0] = [[0.0, root_y, 0.0], list(q_euler_zxy(rz=root_pitch, rx=root_roll, ry=0.0)), list(ONE_S)]
    pose[1][1] = list(q_euler_zxy(rz=pelvis_pitch))
    pose[2][1] = list(q_euler_zxy(rz=spine_pitch, ry=spine_yaw))
    pose[3][1] = list(q_euler_zxy(rz=chest_pitch))
    pose[4][1] = list(q_euler_zxy(rz=neck_base_pitch, ry=neck_base_yaw))
    pose[5][1] = list(q_euler_zxy(rz=neck_mid_pitch, ry=neck_mid_yaw))
    pose[6][1] = list(q_euler_zxy(rz=head_pitch, rx=head_roll, ry=head_yaw))
    pose[7][1] = list(q_axis("z", -jaw_open))
    pose[8][1] = list(q_euler_zxy(rz=ear_l_rot[0], rx=ear_l_rot[1], ry=ear_l_rot[2]))
    pose[9][1] = list(q_euler_zxy(rz=ear_r_rot[0], rx=ear_r_rot[1], ry=ear_r_rot[2]))
    pose[10][1] = list(q_euler_zxy(rz=tail_pitch, ry=tail_yaw))

    world = fk_world_positions(joints, pose)
    if foot_targets is None:
        foot_targets = {}

    for tag, ju, jl, jp, jh in (("fl", 11, 12, 13, 14), ("fr", 15, 16, 17, 18)):
        tx, ty, hoof_pitch = foot_targets.get(tag, (0.36, 0.0, 0.0))
        sh_pos, _ = world[ju]
        p_fwd = q_rot_vec(world[3][1], (1.0, 0.0, 0.0))
        parent_pitch = math.atan2(p_fwd[1], p_fwd[0])

        pastern_world_pitch = hoof_pitch * 0.5
        cp, sp = math.cos(pastern_world_pitch), math.sin(pastern_world_pitch)
        ph_x = 0.02 * cp - (-0.09) * sp
        ph_y = 0.02 * sp + (-0.09) * cp
        dx = (tx - ph_x) - sh_pos[0]
        dy = (ty - ph_y) - sh_pos[1]

        a_world, b_rel = _solve_2bone_ik(dx, dy, 0.37, 0.30, +1.0)
        u_local = a_world - parent_pitch
        b_world = a_world + b_rel
        l_local = b_world - (parent_pitch + u_local)
        p_local = pastern_world_pitch - (parent_pitch + u_local + l_local)
        h_local = hoof_pitch - pastern_world_pitch

        pose[ju][1] = list(q_axis("z", u_local))
        pose[jl][1] = list(q_axis("z", l_local))
        pose[jp][1] = list(q_axis("z", p_local))
        pose[jh][1] = list(q_axis("z", h_local))

    st_to_hk_len = math.hypot(-0.13, -0.22)
    hk_to_pa_len = math.hypot(0.08, -0.32)
    st_rest_a = math.atan2(-0.13, 0.22)
    hk_rest_a = math.atan2(0.08, 0.32)

    for tag, j_hip, j_st, j_hk, j_p, j_h in (("bl", 19, 20, 21, 22, 23), ("br", 24, 25, 26, 27, 28)):
        tx, ty, hoof_pitch = foot_targets.get(tag, (-0.36, 0.0, 0.0))
        p_fwd = q_rot_vec(world[1][1], (1.0, 0.0, 0.0))
        pelvis_world_pitch = math.atan2(p_fwd[1], p_fwd[0])

        stride_dx = tx - (-0.36)
        hip_local = 0.72 * stride_dx + 0.40 * ty
        pose[j_hip][1] = list(q_axis("z", hip_local))

        hip_pos = world[j_hip][0]
        hip_world_pitch = pelvis_world_pitch + hip_local
        ch, sh = math.cos(hip_world_pitch), math.sin(hip_world_pitch)
        st_x = hip_pos[0] + 0.05 * ch - (-0.19) * sh
        st_y = hip_pos[1] + 0.05 * sh + (-0.19) * ch

        pastern_world_pitch = hoof_pitch * 0.5
        cp, sp = math.cos(pastern_world_pitch), math.sin(pastern_world_pitch)
        ph_x = 0.02 * cp - (-0.09) * sp
        ph_y = 0.02 * sp + (-0.09) * cp
        dx = (tx - ph_x) - st_x
        dy = (ty - ph_y) - st_y

        a_world, b_rel = _solve_2bone_ik(dx, dy, st_to_hk_len, hk_to_pa_len, -1.0)
        st_local = (a_world - st_rest_a) - hip_world_pitch
        b_world = a_world + b_rel
        hk_local = (b_world - hk_rest_a) - (hip_world_pitch + st_local)
        p_local = pastern_world_pitch - (hip_world_pitch + st_local + hk_local)
        h_local = hoof_pitch - pastern_world_pitch

        pose[j_st][1] = list(q_axis("z", st_local))
        pose[j_hk][1] = list(q_axis("z", hk_local))
        pose[j_p][1] = list(q_axis("z", p_local))
        pose[j_h][1] = list(q_axis("z", h_local))

    return pose


def sample_deer_idle(joints, t, dur=IDLE_DUR):
    """Alert woodland idle: hooves locked flat at y=0, breathing, neck scan, ear swivels, closed-lip chew."""
    ph = 2.0 * math.pi * (t / dur)
    breath = math.sin(ph)
    scan = math.sin(ph)
    return _deer_pose_from_state(
        joints,
        root_y=0.838 + 0.005 * breath,
        root_pitch=0.008 * math.sin(ph),
        spine_pitch=0.012 * breath,
        neck_base_pitch=-0.03 + 0.025 * math.sin(ph),
        neck_base_yaw=0.14 * scan,
        neck_mid_pitch=0.02 - 0.02 * math.cos(ph),
        neck_mid_yaw=0.11 * scan,
        head_pitch=-0.04 + 0.03 * math.sin(ph + 0.6),
        head_yaw=0.09 * math.sin(ph),
        jaw_open=0.0,
        ear_l_rot=(0.06 * math.sin(ph * 2.0), 0.0, 0.22 * math.sin(ph * 2.0)),
        ear_r_rot=(0.05 * math.cos(ph * 2.0), 0.0, -0.20 * math.sin(ph * 2.0)),
        tail_pitch=0.07 * math.sin(ph * 2.0),
    )


def _walk_foot_xy(phase):
    if phase < WALK_STANCE:
        u = phase / WALK_STANCE
        dx = WALK_STRIDE * (0.5 - u)
        return dx, 0.0, 0.0
    u = (phase - WALK_STANCE) / (1.0 - WALK_STANCE)
    s = smoothstep(u)
    dx = WALK_STRIDE * (-0.5 + s) - WALK_SPEED * WALK_DUR * (1.0 - WALK_STANCE) * u * (1.0 - u) * (1.0 - 2.0 * u)
    lift = 0.115 * (math.sin(math.pi * u) ** 2)
    hoof_pitch = -0.30 * math.sin(math.pi * u) * math.cos(math.pi * u * 0.85)
    return dx, lift, hoof_pitch


def sample_deer_walk(joints, t):
    """Four-beat lateral-sequence woodland deer walk with contact-preserving flat hooves."""
    base_phase = (t / WALK_DUR) % 1.0
    ph_rad = 2.0 * math.pi * base_phase
    rest_x = {"fl": 0.36, "fr": 0.36, "bl": -0.36, "br": -0.36}
    offsets = {"bl": 0.00, "fl": 0.25, "br": 0.50, "fr": 0.75}
    targets = {}
    for tag, off in offsets.items():
        dx, fy, fp = _walk_foot_xy((base_phase + off) % 1.0)
        targets[tag] = (rest_x[tag] + dx, fy, fp)

    return _deer_pose_from_state(
        joints,
        root_y=0.818 + 0.011 * math.cos(2.0 * ph_rad),
        root_pitch=0.022 * math.sin(2.0 * ph_rad),
        root_roll=0.020 * math.sin(ph_rad),
        pelvis_pitch=0.020 * math.sin(2.0 * ph_rad + 0.4),
        spine_pitch=-0.014 * math.cos(2.0 * ph_rad),
        spine_yaw=0.032 * math.sin(ph_rad),
        chest_pitch=-0.018 * math.sin(2.0 * ph_rad),
        neck_base_pitch=-0.10 - 0.045 * math.sin(2.0 * ph_rad + 0.5),
        neck_mid_pitch=-0.05 + 0.035 * math.sin(2.0 * ph_rad + 0.8),
        head_pitch=0.08 - 0.03 * math.sin(2.0 * ph_rad + 1.0),
        jaw_open=0.0,
        ear_l_rot=(0.04 * math.sin(ph_rad), 0.0, 0.08 * math.cos(ph_rad)),
        ear_r_rot=(-0.04 * math.sin(ph_rad), 0.0, -0.08 * math.cos(ph_rad)),
        tail_pitch=0.09 * math.sin(2.0 * ph_rad),
        tail_yaw=0.07 * math.sin(ph_rad),
        foot_targets=targets,
    )


DRINK_FOOT_X = {"fl": 0.52, "fr": 0.16, "bl": -0.36, "br": -0.36}


def sample_deer_drink(joints, t, dur=DRINK_DUR):
    """Lower smoothly arched neck to bank water level with braced straight forelegs and seated jaw sips."""
    s = t / dur
    if s < 0.25:
        dip = smootherstep(s / 0.25)
    elif s < 0.70:
        dip = 1.0
    else:
        dip = 1.0 - smootherstep((s - 0.70) / 0.30)

    sip_env = smoothstep((s - 0.27) / 0.05) * (1.0 - smoothstep((s - 0.66) / 0.05))
    sip_wave = max(0.0, math.sin(2.0 * math.pi * (t - 0.27 * dur) * 1.55))
    jaw_open = 0.275 * sip_env * sip_wave  # 15.8 deg max clean lip opening on seated jaw!
    swallow = smoothstep((s - 0.72) / 0.06) * (1.0 - smoothstep((s - 0.84) / 0.08))

    targets = {tag: (x, 0.0, 0.0) for tag, x in DRINK_FOOT_X.items()}

    # Distribute neck arch evenly across chest, neck_base, and neck_mid so withers stay smooth!
    return _deer_pose_from_state(
        joints,
        root_y=lerp(0.830, 0.854, dip),
        root_pitch=lerp(0.0, -0.125, dip),
        chest_pitch=lerp(0.0, -0.175, dip),
        neck_base_pitch=lerp(-0.03, -1.56, dip) + 0.025 * sip_env * sip_wave,
        neck_mid_pitch=lerp(0.02, -0.34, dip) - 0.020 * sip_env * sip_wave,
        head_pitch=lerp(-0.04, 0.64, dip) + 0.06 * swallow - 0.035 * sip_env * sip_wave,
        head_yaw=0.06 * math.sin(2.0 * math.pi * s) * (1.0 - 0.88 * dip),
        jaw_open=jaw_open + 0.04 * swallow,
        ear_l_rot=(lerp(0.0, -0.18, dip), 0.0, lerp(0.0, -0.24, dip) + 0.12 * sip_env * math.sin(t * 4.0)),
        ear_r_rot=(lerp(0.0, -0.18, dip), 0.0, lerp(0.0, 0.24, dip) - 0.12 * sip_env * math.sin(t * 4.0)),
        tail_pitch=0.05 * math.sin(2.0 * math.pi * s * 2.0),
        foot_targets=targets,
    )


def _audition_deer_travel_x(t):
    """Exact world-X displacement for the continuous 8.6 s audition choreography (matches gait.rs!)."""
    # 0.00..1.40: idle (v=0)
    # 1.40..2.00: smoothstep ramp 0 -> WALK_SPEED (dist = 0.30 * WALK_SPEED)
    # 2.00..4.40: steady walk (dist = 2.40 * WALK_SPEED)
    # 4.40..5.00: smoothstep brake WALK_SPEED -> 0 (dist = 0.30 * WALK_SPEED)
    # 5.00..8.60: drink (v=0)
    if t <= 1.40:
        return 0.0
    if t < 2.00:
        u = (t - 1.40) / 0.60
        return WALK_SPEED * 0.60 * (u * u * u * (1.0 - 0.5 * u))
    d_ramp = 0.30 * WALK_SPEED
    if t <= 4.40:
        return d_ramp + WALK_SPEED * (t - 2.00)
    d_walk = d_ramp + WALK_SPEED * 2.40
    if t < 5.00:
        u = (t - 4.40) / 0.60
        return d_walk + WALK_SPEED * 0.60 * (u - u * u * u + 0.5 * u * u * u * u)
    return d_walk + 0.30 * WALK_SPEED


# Staggered 4-beat world-space footstep schedule for 1.40..5.00 s:
# Each leg lifts ONE AT A TIME on its lateral-sequence beat so >= 2-3 hooves are ALWAYS planted on y = 0!
def _build_audition_foot_schedules():
    rest_x = {"fl": 0.36, "fr": 0.36, "bl": -0.36, "br": -0.36}
    # Strictly staggered 4-beat lateral swing windows (4 steps per leg over 1.40..4.96 s):
    # Keeps every hoof well inside IK reach (zero 180-deg knee singularity!) AND >= 2-3 hooves on y = 0 at every frame!
    swing_windows = {
        "bl": [(1.42, 1.76), (2.28, 2.62), (3.14, 3.48), (3.98, 4.30)],
        "fl": [(1.64, 1.98), (2.50, 2.84), (3.36, 3.70), (4.20, 4.52)],
        "br": [(1.86, 2.20), (2.72, 3.06), (3.58, 3.92), (4.42, 4.74)],
        "fr": [(2.06, 2.40), (2.92, 3.26), (3.78, 4.12), (4.64, 4.96)],
    }

    # Compute exact planted world-X targets for each stance interval
    x_end = _audition_deer_travel_x(5.00)
    schedules = {}
    for tag, wins in swing_windows.items():
        # Start planted at rest_x[tag] (world_x = rest_x[tag] since X(0)=0)
        plants = [rest_x[tag]]
        for idx, (ts, te) in enumerate(wins):
            if idx == len(wins) - 1:
                # Final step lands cleanly on the braced drink target!
                plants.append(x_end + DRINK_FOOT_X[tag])
            else:
                # Mid-walk step lands slightly ahead of root at landing time so stance tracks cleanly under hip/shoulder
                t_mid_next = 0.5 * (te + wins[idx + 1][0])
                plants.append(_audition_deer_travel_x(t_mid_next) + rest_x[tag])
        schedules[tag] = (wins, plants)
    return schedules


_AUDITION_SCHEDULES = _build_audition_foot_schedules()


def _audition_foot_target(tag, t):
    wins, plants = _AUDITION_SCHEDULES[tag]
    cur_root_x = _audition_deer_travel_x(t)
    for idx, (ts, te) in enumerate(wins):
        if t < ts:
            return plants[idx] - cur_root_x, 0.0, 0.0
        if t <= te:
            u = (t - ts) / (te - ts)
            s = smootherstep(u)
            wx = lerp(plants[idx], plants[idx + 1], s)
            lift = 0.095 * (math.sin(math.pi * u) ** 2)
            hoof_pitch = -0.28 * math.sin(math.pi * u) * math.cos(math.pi * u * 0.85)
            return wx - cur_root_x, lift, hoof_pitch
    return plants[-1] - cur_root_x, 0.0, 0.0


def sample_deer_audition(joints, t):
    """Continuous 8.6 s audition choreography: idle -> grounded 4-beat walk -> smooth brake -> braced drink (ZERO snaps/levitation!)."""
    if t <= 1.40:
        # Smooth idle with exact 1.40 s period so head/neck yaw returns cleanly to 0 at t = 1.40 s!
        return sample_deer_idle(joints, t, dur=1.40)
    if t < 5.00:
        # Smooth activity envelope: ramps 0 -> 1 over 1.40..2.00 s, holds 1, ramps 1 -> 0 over 4.40..5.00 s
        if t < 2.00:
            env = smootherstep((t - 1.40) / 0.60)
        elif t <= 4.40:
            env = 1.0
        else:
            env = 1.0 - smootherstep((t - 4.40) / 0.60)
        # Smooth root_y bridge from idle (0.838) -> walk (0.798, avoiding 180-deg IK singularity!) -> drink start (0.830)
        base_ry = lerp(0.838, 0.830, smootherstep((t - 1.40) / 3.60))
        ph_rad = 2.0 * math.pi * ((t - 1.40) / WALK_DUR)
        targets = {tag: _audition_foot_target(tag, t) for tag in ("fl", "fr", "bl", "br")}
        return _deer_pose_from_state(
            joints,
            root_y=lerp(base_ry, 0.798 + 0.010 * math.cos(2.0 * ph_rad), env),
            root_pitch=0.020 * math.sin(2.0 * ph_rad) * env,
            root_roll=0.018 * math.sin(ph_rad) * env,
            pelvis_pitch=0.018 * math.sin(2.0 * ph_rad + 0.4) * env,
            spine_pitch=-0.012 * math.cos(2.0 * ph_rad) * env,
            spine_yaw=0.030 * math.sin(ph_rad) * env,
            chest_pitch=-0.016 * math.sin(2.0 * ph_rad) * env,
            neck_base_pitch=lerp(-0.03, -0.10 - 0.04 * math.sin(2.0 * ph_rad + 0.5), env),
            neck_mid_pitch=lerp(0.02, -0.05 + 0.03 * math.sin(2.0 * ph_rad + 0.8), env),
            head_pitch=lerp(-0.04, 0.07 - 0.025 * math.sin(2.0 * ph_rad + 1.0), env),
            jaw_open=0.0,
            ear_l_rot=(0.04 * math.sin(ph_rad) * env, 0.0, 0.08 * math.cos(ph_rad) * env),
            ear_r_rot=(-0.04 * math.sin(ph_rad) * env, 0.0, -0.08 * math.cos(ph_rad) * env),
            tail_pitch=0.08 * math.sin(2.0 * ph_rad) * env,
            tail_yaw=0.06 * math.sin(ph_rad) * env,
            foot_targets=targets,
        )
    return sample_deer_drink(joints, t - 5.00, dur=3.60)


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
    """Build complete deer master, textures, glTF, continuous audition clip, and standalone named clips."""
    reset_scene()
    out_dir.mkdir(parents=True, exist_ok=True)
    albedo_path, normal_path = generate_deer_textures(out_dir)
    joints = deer_skeleton()
    parts = build_deer_geometry(joints)
    arm_obj = create_blender_armature("deer_armature", joints)
    vertices, triangles = extract_skinned_mesh(parts, joints)
    blend_path, gltf_path = attach_material_and_export(
        "deer", parts, arm_obj, albedo_path, normal_path, out_dir, joints=joints
    )

    def sample_clip(fn, dur, loop):
        n = int(round(dur * KEY_RATE))
        frames = [fn(joints, i / KEY_RATE) for i in range(n)]
        if not loop:
            frames.append(fn(joints, dur))
        return frames

    idle_poses = sample_clip(sample_deer_idle, IDLE_DUR, loop=True)       # 144 frames
    walk_poses = sample_clip(sample_deer_walk, WALK_DUR, loop=True)       # 84 frames
    drink_poses = sample_clip(sample_deer_drink, DRINK_DUR, loop=False)   # 265 frames
    audition_poses = sample_clip(sample_deer_audition, AUDITION_DUR, loop=True)  # 516 frames

    _write_thanim(out_dir / "deer_idle.thanim", joints, vertices, triangles, IDLE_DUR, idle_poses)
    _write_thanim(out_dir / "deer_walk.thanim", joints, vertices, triangles, WALK_DUR, walk_poses)
    _write_thanim(out_dir / "deer_drink.thanim", joints, vertices, triangles, DRINK_DUR, drink_poses)
    _write_thanim(out_dir / "deer.thanim", joints, vertices, triangles, AUDITION_DUR, audition_poses)

    min_muzzle_y = 999.0
    max_jaw_rad = 0.0
    max_stance_sole_y = 0.0
    min_carpus_deg = 180.0
    for frame in drink_poses:
        w = fk_world_positions(joints, frame)
        h_pos, h_rot = w[6]
        off = q_rot_vec(h_rot, (0.27, -0.06, 0.0))
        min_muzzle_y = min(min_muzzle_y, h_pos[1] + off[1])
        jq = frame[7][1]
        ang = 2.0 * math.atan2(abs(jq[2]), abs(jq[3]))
        max_jaw_rad = max(max_jaw_rad, ang)
        for jh in (14, 18, 23, 28):
            max_stance_sole_y = max(max_stance_sole_y, abs(w[jh][0][1]))
        for js, jk, jp in ((11, 12, 13), (15, 16, 17)):
            v1 = (w[js][0][0] - w[jk][0][0], w[js][0][1] - w[jk][0][1])
            v2 = (w[jp][0][0] - w[jk][0][0], w[jp][0][1] - w[jk][0][1])
            c = max(-1.0, min(1.0, (v1[0] * v2[0] + v1[1] * v2[1]) / (math.hypot(*v1) * math.hypot(*v2))))
            min_carpus_deg = min(min_carpus_deg, math.degrees(math.acos(c)))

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
        "drink_min_foreleg_carpus_deg": round(min_carpus_deg, 2),
        "drink_max_hoof_y_err_m": round(max_stance_sole_y, 5),
        "clips": {
            "idle": {"file": "deer_idle.thanim", "duration_s": IDLE_DUR, "frames": len(idle_poses)},
            "walk": {"file": "deer_walk.thanim", "duration_s": WALK_DUR, "frames": len(walk_poses), "stride_m": WALK_STRIDE},
            "drink": {"file": "deer_drink.thanim", "duration_s": DRINK_DUR, "frames": len(drink_poses)},
            "audition": {"file": "deer.thanim", "duration_s": AUDITION_DUR, "frames": len(audition_poses)},
        },
    }
