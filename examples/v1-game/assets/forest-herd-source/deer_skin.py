"""The buck's and the hind's skins on the deer's one skeleton: form, weights and coat."""
import math

import numpy as np

from deer_motion import REST, SIDE, SKELETON
from sculpt import (Skin, add_ellipsoid_to_bm, add_loft_to_bm, blend, build_part_object, build_remeshed_object,
                    cloud, leaf, noise, ramp, spline, step, tine, tube)

J = SKELETON.index
BODY, EYES, EARS_L, EARS_R, TAIL, HOOVES, HORNS = range(7)

# The torso from rump to breast: x, top, bottom, half width.
TORSO = [
    (-0.592, 0.900, 0.800, 0.030), (-0.560, 0.932, 0.745, 0.078), (-0.490, 0.950, 0.705, 0.118),
    (-0.400, 0.960, 0.672, 0.140), (-0.290, 0.953, 0.636, 0.143), (-0.170, 0.936, 0.598, 0.146),
    (-0.040, 0.926, 0.562, 0.152), (0.080, 0.930, 0.537, 0.150), (0.190, 0.946, 0.526, 0.136),
    (0.280, 0.952, 0.540, 0.118), (0.360, 0.930, 0.580, 0.103), (0.430, 0.895, 0.640, 0.078),
    (0.475, 0.850, 0.705, 0.040),
]


def body(buck):
    heavy = 1.0 if buck else 0.0

    def build(bm, uv):
        rows = spline([(x, (t + b) / 2, (t - b) / 2, w * (1.0 + 0.03 * heavy)) for x, t, b, w in TORSO], 44)
        rings = []
        for x, y, r, w in rows:
            ring = []
            for j in range(28):
                a = math.tau * j / 28
                up = math.sin(a)
                # Widest a little below the middle, narrow at the withers and the breastbone.
                withers = 0.30 * step((x - 0.02) / 0.22) * max(0.0, up) ** 1.5
                keel = 0.22 * step((x + 0.10) / 0.25) * max(0.0, -up) ** 1.6
                ring.append((x, y + r * up, w * math.cos(a) * (1 - withers - keel)))
            rings.append(ring)
        add_loft_to_bm(bm, rings, uv, (0, 1), (0, 1))
        thick = 1.16 if buck else 0.93
        tube(bm, uv, [
            (0.300, 0.775, 0.165, 0.092), (0.385, 0.840, 0.137 * thick, 0.083 * thick),
            (0.465, 0.930, 0.108 * thick, 0.068 * thick), (0.535, 1.030, 0.086 * thick, 0.057 * thick),
            (0.595, 1.130, 0.072 * thick, 0.050 * thick), (0.650, 1.225, 0.064, 0.047)], 26, 22)
        # Skull, face and muzzle, the lower jaw closed against it.
        tube(bm, uv, [
            (0.612, 1.262, 0.036, 0.034), (0.640, 1.262, 0.056, 0.051), (0.690, 1.256, 0.063, 0.060),
            (0.740, 1.236, 0.057, 0.055), (0.790, 1.209, 0.044, 0.041), (0.840, 1.181, 0.035, 0.031),
            (0.885, 1.157, 0.029, 0.0250), (0.918, 1.140, 0.0245, 0.0235), (0.938, 1.130, 0.017, 0.018),
            (0.948, 1.125, 0.008, 0.010)], 34, 20)
        tube(bm, uv, [
            (0.700, 1.185, 0.024, 0.036), (0.750, 1.166, 0.022, 0.032), (0.810, 1.139, 0.017, 0.023),
            (0.865, 1.115, 0.013, 0.018), (0.905, 1.101, 0.011, 0.015), (0.922, 1.097, 0.006, 0.008)], 20, 14)
        for s in (-1, 1):
            add_ellipsoid_to_bm(bm, (0.712, 1.208, s * 0.030), (0.052, 0.042, 0.027), rot_z=-0.45)  # cheek
            add_ellipsoid_to_bm(bm, (0.722, 1.277, s * 0.040), (0.034, 0.014, 0.017), rot_z=-0.40)  # brow
            # Shoulder blade, upper arm and breast.
            add_ellipsoid_to_bm(bm, (0.275, 0.770, s * 0.074), (0.115, 0.150, 0.046), rot_z=-0.30, u_seg=20, v_seg=14)
            add_ellipsoid_to_bm(bm, (0.330, 0.710, s * 0.088), (0.075, 0.095, 0.042), rot_z=0.25, u_seg=20, v_seg=14)
            z = s * 0.095
            fore = [
                (0.262, 0.690, 0.052, 0.034), (0.290, 0.610, 0.050, 0.034), (0.312, 0.530, 0.038, 0.030),
                (0.322, 0.450, 0.0265, 0.024), (0.326, 0.405, 0.0245, 0.0235), (0.327, 0.375, 0.0245, 0.0230),
                (0.320, 0.335, 0.0185, 0.0180), (0.317, 0.250, 0.0150, 0.0150), (0.314, 0.160, 0.0150, 0.0150),
                (0.313, 0.115, 0.0195, 0.0185), (0.318, 0.092, 0.0185, 0.0180), (0.329, 0.066, 0.0165, 0.0185),
                (0.338, 0.046, 0.0190, 0.0215)]
            tube(bm, uv, fore, 46, 16, z)
            # Haunch and thigh, then gaskin, hock and cannon.
            add_ellipsoid_to_bm(bm, (-0.405, 0.810, s * 0.085), (0.150, 0.135, 0.062), rot_z=-0.35, u_seg=22, v_seg=16)
            add_ellipsoid_to_bm(bm, (-0.330, 0.715, s * 0.090), (0.112, 0.110, 0.054), rot_z=-0.55, u_seg=22, v_seg=16)
            z = s * 0.105
            hind = [
                (-0.430, 0.860, 0.100, 0.045), (-0.418, 0.760, 0.140, 0.056), (-0.380, 0.655, 0.112, 0.048), (-0.378, 0.555, 0.070, 0.037),
                (-0.418, 0.495, 0.044, 0.028), (-0.452, 0.447, 0.0310, 0.0220), (-0.464, 0.410, 0.0265, 0.0205),
                (-0.455, 0.360, 0.0205, 0.0180), (-0.441, 0.270, 0.0170, 0.0160), (-0.425, 0.165, 0.0165, 0.0155),
                (-0.417, 0.118, 0.0205, 0.0190), (-0.411, 0.093, 0.0190, 0.0185), (-0.400, 0.066, 0.0170, 0.0190),
                (-0.391, 0.046, 0.0195, 0.0215)]
            tube(bm, uv, hind, 50, 16, z)
            add_ellipsoid_to_bm(bm, (-0.476, 0.448, z), (0.014, 0.026, 0.012), rot_z=0.35)  # point of hock

    return build_remeshed_object("coat", build, lambda *_: (0, 0), voxel_size=0.0068, smooth_iters=7,
                                 smooth_factor=0.5, decimate_ratio=0.155)


def body_weights(p):
    x, y, z = p
    side = abs(z)
    out = {}

    def give(joint, w):
        out[J[joint]] = out.get(J[joint], 0) + w

    fore = step((0.755 - y) / 0.15) * step((x - 0.16) / 0.11) * step((0.52 - x) / 0.06) * step((side - 0.030) / 0.045)
    hind = step((0.900 - y) / 0.25) * step((-0.150 - x) / 0.15) * step((side - 0.030) / 0.045)
    # Along the trunk, then up the neck by distance along its line.
    trunk = 1 - fore - hind
    along = (x - 0.36) * 0.565 + (y - 0.80) * 0.825
    neck = step((x - 0.31) / 0.12) * step((y - 0.72) / 0.16) * step((along + 0.02) / 0.10)
    a = step((x + 0.27) / 0.24)
    b = step((x - 0.00) / 0.22)
    give("pelvis", trunk * (1 - neck) * (1 - a))
    give("spine", trunk * (1 - neck) * a * (1 - b))
    give("chest", trunk * (1 - neck) * a * b)
    mid = step((along - 0.13) / 0.19)
    head = step((along - 0.425) / 0.085) * step((x - 0.585) / 0.05)
    mouth = 1.150 - 0.50 * (x - 0.79)
    jaw = step((x - 0.745) / 0.05) * step((mouth - y) / 0.012 + 0.5)
    give("neck_base", trunk * neck * (1 - mid))
    give("neck_mid", trunk * neck * mid * (1 - head))
    give("head", trunk * neck * mid * head * (1 - jaw))
    give("jaw", trunk * neck * mid * head * jaw)
    if fore > 0:
        tag = "fl" if z < 0 else "fr"
        knee, fetlock, hoof = step((0.430 - y) / 0.090), step((0.128 - y) / 0.045), step((0.074 - y) / 0.028)
        give(f"leg_{tag}_upper", fore * (1 - knee))
        give(f"leg_{tag}_lower", fore * knee * (1 - fetlock))
        give(f"leg_{tag}_pastern", fore * knee * fetlock * (1 - hoof))
        give(f"leg_{tag}_hoof", fore * knee * fetlock * hoof)
    if hind > 0:
        tag = "bl" if z < 0 else "br"
        # The knee bends across the thigh's front edge, so its blend follows the shin.
        stifle = step((0.700 - y - 0.25 * (x + 0.30)) / 0.23)
        hock, fetlock, hoof = step((0.475 - y) / 0.085), step((0.133 - y) / 0.045), step((0.074 - y) / 0.028)
        full = 0.85 * math.exp(-(((x + 0.375) / 0.120) ** 2 + ((y - 0.655) / 0.105) ** 2)) * step((side - 0.07) / 0.05)
        for joint in list(out):
            out[joint] *= 1 - full
        give(f"leg_{tag}_haunch", full)
        hind *= 1 - full
        give(f"leg_{tag}_hip", hind * (1 - stifle))
        give(f"leg_{tag}_stifle", hind * stifle * (1 - hock))
        give(f"leg_{tag}_hock", hind * stifle * hock * (1 - fetlock))
        give(f"leg_{tag}_pastern", hind * stifle * hock * fetlock * (1 - hoof))
        give(f"leg_{tag}_hoof", hind * stifle * hock * fetlock * hoof)
    return out


def hooves():
    """Two pointed claws to each hoof and the dew claws behind the fetlock."""
    def build(bm, uv):
        for tag, side in SIDE.items():
            x0, _, z0 = REST[f"leg_{tag}_hoof"]
            for claw in (-1, 1):
                rings = []
                for y, back, front, w in ((0.058, -0.020, 0.014, 0.0100), (0.036, -0.024, 0.026, 0.0125),
                                          (0.012, -0.026, 0.040, 0.0135), (0.0, -0.026, 0.044, 0.0130)):
                    ring = []
                    for j in range(12):
                        a = math.tau * j / 12
                        c, s = math.cos(a), math.sin(a)
                        taper = 1 - 0.55 * step((c + 0.1) / 1.1)
                        ring.append((x0 + (back + front) / 2 + c * (front - back) / 2, y,
                                     z0 + claw * (0.0118 - 0.003 * step(c)) + s * w * taper))
                    rings.append(ring)
                add_loft_to_bm(bm, rings, uv, (0, 1), (0, 1))
                fx, fy, fz = REST[f"leg_{tag}_pastern"]
                add_ellipsoid_to_bm(bm, (fx - 0.014, fy - 0.010, fz + claw * 0.010), (0.006, 0.010, 0.006), rot_z=-0.4, u_seg=8, v_seg=6)
    return build_part_object("hooves", build, subsurf_levels=0)


def hoof_weights(p):
    tag = ("f" if p[0] > 0 else "b") + ("l" if p[2] < 0 else "r")
    return {J[f"leg_{tag}_{'hoof' if p[1] < 0.065 else 'pastern'}"]: 1.0}


def eyes(bm, uv):
    for s in (-1, 1):
        add_ellipsoid_to_bm(bm, (0.734, 1.255, s * 0.0465), (0.0190, 0.0165, 0.0120), rot_z=-0.35, u_seg=14, v_seg=10)


def ear(side):
    def build(bm, uv):
        root = (0.640, 1.288, side * 0.040)
        tip = (0.588, 1.392, side * 0.148)
        leaf(bm, uv, root, tip, (0.30, 0.62, -side * 0.42) if side > 0 else (-0.30, -0.62, -0.42), 0.033, 0.020, 0.0035, 11, 9,
             outline=lambda v: (0.42 + 0.58 * math.sin(math.pi * min(1.0, v * 1.05) ** 0.75)) * (1 - v ** 5) ** 0.8)
    return build


def tail(bm, uv):
    rows = [(-0.545, 0.905, 0.028, 0.030), (-0.585, 0.880, 0.024, 0.034), (-0.612, 0.830, 0.021, 0.036),
            (-0.622, 0.775, 0.017, 0.031), (-0.622, 0.725, 0.011, 0.020), (-0.618, 0.690, 0.004, 0.007)]
    tube(bm, uv, rows, 16, 12)


def antlers(bm, uv):
    for s in (-1, 1):
        beam = [((0.655, 1.285, s * 0.030), 0.0165), ((0.640, 1.335, s * 0.046), 0.0135), ((0.606, 1.400, s * 0.092), 0.0125),
                ((0.606, 1.468, s * 0.150), 0.0118), ((0.652, 1.520, s * 0.186), 0.0100), ((0.722, 1.545, s * 0.180), 0.0075),
                ((0.785, 1.552, s * 0.140), 0.0030)]
        tine(bm, uv, beam, 10, 24)
        for points in (
            [((0.640, 1.338, s * 0.048), 0.0085), ((0.668, 1.372, s * 0.050), 0.0070), ((0.690, 1.412, s * 0.044), 0.0022)],
            [((0.605, 1.462, s * 0.146), 0.0100), ((0.590, 1.530, s * 0.150), 0.0078), ((0.604, 1.602, s * 0.138), 0.0024)],
            [((0.652, 1.518, s * 0.185), 0.0088), ((0.650, 1.575, s * 0.182), 0.0066), ((0.668, 1.630, s * 0.164), 0.0022)],
            [((0.718, 1.543, s * 0.181), 0.0066), ((0.722, 1.582, s * 0.172), 0.0050), ((0.738, 1.618, s * 0.156), 0.0020)],
        ):
            tine(bm, uv, points, 8, 9)
        add_ellipsoid_to_bm(bm, (0.654, 1.292, s * 0.031), (0.021, 0.008, 0.020), rot_z=0.35)  # burr


CREAM, TAN, BROWN, DARK = (0.86, 0.81, 0.73), (0.590, 0.455, 0.325), (0.470, 0.350, 0.245), (0.285, 0.212, 0.152)


def coat(buck):
    top = spline([(x, t, 0, 0) for x, t, _, _ in TORSO], 80)
    low = spline([(x, b, 0, 0) for x, _, b, _ in TORSO], 80)

    def paint(p, n, part, light):
        x, y, z = p.T
        side = np.abs(z)
        back = np.interp(x, top[:, 0], top[:, 1])
        belly = np.interp(x, low[:, 0], low[:, 1])
        leg = ramp(-y, -0.62, -0.50)
        neck = ramp(x, 0.40, 0.52) * ramp(y, 0.90, 1.0)
        # Hair lies back along the trunk and down the legs: long thin strands and soft tufts.
        body_hair = noise(p * [34, 260, 260]) * 0.6 + noise(p * [70, 420, 420] + 9) * 0.4
        leg_hair = noise(p * [260, 34, 260]) * 0.6 + noise(p * [420, 70, 420] + 9) * 0.4
        hair = body_hair * (1 - leg) + leg_hair * leg
        tuft = cloud(p * [9, 16, 16] + 3, 4)
        height = np.clip((y - belly) / np.maximum(back - belly, 1e-3), 0, 1)
        c = np.tile(np.array(BROWN), (len(p), 1))
        c = blend(c, TAN, ramp(-height, -0.62, -0.25) * (1 - neck) * 0.75)
        c = blend(c, TAN, leg * 0.65)
        c = blend(c, DARK, ramp(height + 0.10 * (tuft - 0.5), 0.80, 1.0) * (1 - neck) * ramp(-x, -0.50, -0.36) * 0.80)
        crest = neck * ramp(-(x - 0.36) * 0.825 + (y - 0.80) * 0.565, 0.015, 0.075) * (y < 1.27)
        c = blend(c, DARK, crest * 0.5)
        wobble = 0.05 * (tuft - 0.5)
        under = ramp(-n[:, 1], 0.30, 0.80) * ramp(-height, -0.30, -0.08) * (1 - leg) * ramp(-x, -0.30, -0.12)
        c = blend(c, CREAM, np.clip(under, 0, 1) * 0.95)
        inner = leg * ramp(-n[:, 2] * np.sign(z), 0.25, 0.75) * ramp(y, 0.44, 0.60)
        c = blend(c, CREAM, inner * 0.75)
        rump = ramp(-x + wobble, 0.545, 0.585) * ramp(y, 0.70, 0.76) * ramp(-side, -0.085, -0.055)
        c = blend(c, CREAM, rump)
        throat = ramp((x - 0.655) * 0.75 - (y - 1.150) * 0.66 + wobble, -0.010, 0.012) * ramp(y, 1.03, 1.06) * ramp(-x, -0.745, -0.715) * ramp(-y, -1.185, -1.165) * ramp(-side, -0.05, -0.035)
        c = blend(c, CREAM, throat * 0.92)
        # Face: a dark forehead, pale rings at eye and muzzle, a white chin and a wet black nose.
        head = ramp(x, 0.66, 0.70) * ramp(y - 1.12 + 0.55 * (x - 0.75), -0.03, 0.0)
        ridge = head * ramp(n[:, 1], 0.45, 0.85)
        c = blend(c, DARK, ridge * 0.55)
        ring = np.exp(-(((x - 0.735) / 0.030) ** 2 + ((y - 1.256) / 0.026) ** 2) ** 2) * (side > 0.03)
        c = blend(c, (0.70, 0.60, 0.48), ring * 0.45)
        lid = np.exp(-(((x - 0.735) / 0.021) ** 2 + ((y - 1.255) / 0.018) ** 2) ** 3) * (side > 0.03)
        c = blend(c, (0.10, 0.075, 0.06), lid * 0.85)
        muzzle = (x - 0.79) * 0.88 - (y - 1.205) * 0.47
        band = np.exp(-((muzzle - 0.118) / 0.018) ** 2) * (x > 0.80)
        c = blend(c, CREAM, band * 0.80)
        chin = ramp(-(y - (1.128 - 0.50 * (x - 0.83))), -0.004, 0.006) * ramp(x, 0.74, 0.80) * (y > 1.05)
        c = blend(c, CREAM, chin * 0.92)
        lip = np.exp(-((y - (1.128 - 0.50 * (x - 0.83))) / 0.0035) ** 2) * ramp(x, 0.83, 0.86) * (y > 1.05)
        c = blend(c, (0.10, 0.08, 0.07), lip * 0.75)
        nose = ramp(muzzle, 0.139, 0.148) * ramp(y - (1.128 - 0.50 * (x - 0.83)), 0.0, 0.006)
        c = blend(c, (0.060, 0.052, 0.050), nose)
        knee = np.exp(-((y - 0.39) / 0.05) ** 2) * (x > 0) * ramp(n[:, 0], 0.2, 0.8)
        c = blend(c, DARK, knee * 0.35)
        c = blend(c, DARK, ramp(-y, -0.115, -0.070) * 0.55)
        fur = 1 + 0.26 * (hair - 0.5) + 0.22 * (tuft - 0.5)
        c = c * np.where(nose > 0.5, 1, fur)[:, None]

        horn = part == HORNS
        if horn.any():
            q = p[horn]
            tip = ramp(q[:, 1], 1.36, 1.60)[:, None]
            grain = (0.82 + 0.36 * cloud(q * [60, 25, 60], 3))[:, None]
            c[horn] = (np.array((0.36, 0.265, 0.180)) * (1 - tip) + np.array((0.74, 0.655, 0.53)) * tip) * grain
        for index, s in ((EARS_L, -1), (EARS_R, 1)):
            e = part == index
            if e.any():
                q, m = p[e], n[e]
                inside = ramp(m[:, 0] * 0.80 - m[:, 1] * 0.25 + m[:, 2] * s * 0.35, 0.05, 0.40)
                strand = 1 + 0.35 * (noise(q * [150, 60, 150]) - 0.5)
                far = ramp(np.linalg.norm(q - [0.640, 1.288, s * 0.040], axis=1), 0.10, 0.155)
                outer = blend(np.tile(np.array(BROWN) * 0.92, (len(q), 1)), DARK, far * 0.7)
                c[e] = blend(outer, (0.75, 0.66, 0.56), inside * 0.85) * strand[:, None]
        t = part == TAIL
        if t.any():
            q, m = p[t], n[t]
            white = ramp(m[:, 0], 0.05, 0.40)
            edge = ramp(np.abs(q[:, 2]), 0.027, 0.034)
            c[t] = blend(np.tile(np.array(BROWN) * 0.85, (len(q), 1)), (0.93, 0.90, 0.85), np.maximum(white, edge)) \
                * (1 + 0.25 * (noise(q * [200, 40, 200]) - 0.5))[:, None]
        c *= (0.50 + 0.50 * ramp(light, 0.10, 0.85))[:, None]
        c[part == EYES] = (0.030, 0.022, 0.018)
        c[part == HOOVES] = np.array((0.130, 0.112, 0.100)) * (0.8 + 0.4 * noise(p[part == HOOVES] * [60, 200, 60]))[:, None]
        return c
    return paint


def skin(name, buck):
    only = lambda joint: (lambda _p: {J[joint]: 1.0})
    whole = body(buck)
    for v in whole.data.vertices:
        if v.co.y < 0.034:
            v.co.y = 0.034

    def tail_weights(p):
        w = step((-0.548 - p[0]) / 0.035)
        return {J["pelvis"]: 1 - w, J["tail"]: w}

    parts = [
        (whole, body_weights, 40, lambda p: p[1] < 0.46 or (p[0] > 0.76 and p[1] > 1.0)),
        (build_part_object("eyes", eyes, subsurf_levels=0), only("head"), 0, None),
        (build_part_object("ear_l", ear(-1), subsurf_levels=0), only("ear_l"), 0, None),
        (build_part_object("ear_r", ear(1), subsurf_levels=0), only("ear_r"), 0, None),
        (build_part_object("tail", tail, subsurf_levels=0), tail_weights, 2, None),
        (hooves(), hoof_weights, 0, None),
    ]
    if buck:
        parts.append((build_part_object("antlers", antlers, subsurf_levels=0), only("head"), 0, None))
    return Skin(name, parts, SKELETON.source())
