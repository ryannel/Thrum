"""The hawk's skin: a sculpted body and a blade for every flight feather and its coverts."""
import math

import numpy as np

from hawk_motion import FEATHERS, REST, SIDES, SKELETON
from sculpt import (Skin, add_ellipsoid_to_bm, add_loft_to_bm, blend, build_part_object, build_remeshed_object,
                    cloud, leaf, noise, ramp, step, tube)

J = SKELETON.index
BODY = [
    (-0.172, 0.245, 0.012, 0.022), (-0.140, 0.244, 0.030, 0.040), (-0.090, 0.241, 0.051, 0.057),
    (-0.030, 0.239, 0.068, 0.069), (0.030, 0.244, 0.076, 0.074), (0.080, 0.254, 0.072, 0.071),
    (0.125, 0.268, 0.058, 0.060), (0.160, 0.284, 0.047, 0.050), (0.192, 0.298, 0.043, 0.046),
    (0.220, 0.304, 0.038, 0.041), (0.243, 0.302, 0.029, 0.031), (0.258, 0.299, 0.017, 0.019)]


def body():
    def build(bm, uv):
        tube(bm, uv, BODY, 40, 24)
        for s in SIDES.values():
            add_ellipsoid_to_bm(bm, (0.222, 0.323, s * 0.023), (0.025, 0.008, 0.013), rot_z=-0.10)  # brow
            # The feathered shank: broad at the flank, tapering to the ankle.
            tube(bm, uv, [(0.028, 0.235, 0.040, 0.026), (0.016, 0.200, 0.036, 0.024), (0.000, 0.160, 0.026, 0.019),
                          (-0.014, 0.125, 0.015, 0.013), (-0.021, 0.106, 0.008, 0.008)], 22, 14, s * 0.039)
    return build_remeshed_object("plumage", build, lambda *_: (0, 0), voxel_size=0.0042, smooth_iters=5,
                                 smooth_factor=0.5, decimate_ratio=0.24)


def body_weights(p):
    x, y, z = p
    chest, neck, head = step((x - 0.01) / 0.07), step((x - 0.105) / 0.05), step((x - 0.160) / 0.045)
    rump = step((-0.115 - x) / 0.045)
    leg = step((0.222 - y) / 0.045) * step((abs(z) - 0.004) / 0.018) * step((0.075 - x) / 0.03) * step((x + 0.065) / 0.03)
    out = {"tail": rump, "body": (1 - rump) * (1 - chest), "chest": chest * (1 - neck),
           "neck": chest * neck * (1 - head), "head": chest * neck * head}
    out = {J[k]: w * (1 - leg) for k, w in out.items()}
    tag = "l" if z < 0 else "r"
    ankle = step((0.118 - y) / 0.018)
    out[J[f"leg_{tag}_thigh"]] = leg * (1 - ankle)
    out[J[f"leg_{tag}_tarsus"]] = leg * ankle
    return out


def feet(bm, uv):
    for s in SIDES.values():
        z = s * 0.040
        tube(bm, uv, [(-0.022, 0.116, 0.0068, 0.0060), (-0.016, 0.085, 0.0056, 0.0050), (-0.006, 0.045, 0.0056, 0.0050),
                      (0.000, 0.020, 0.0080, 0.0085), (0.002, 0.010, 0.0060, 0.0080)], 10, 8, z)
        for a, length in ((-0.42, 0.040), (0.0, 0.050), (0.45, 0.038), (math.pi - 0.1, 0.030)):
            c, d = math.cos(a), math.sin(a)
            rings = []
            # A toe with a pad under each joint, then a talon curving down off its end.
            for u, y, r in ((0.0, 0.013, 0.0062), (0.30, 0.0105, 0.0050), (0.45, 0.0100, 0.0056), (0.75, 0.0080, 0.0044),
                            (0.95, 0.0085, 0.0048), (1.08, 0.0120, 0.0034), (1.25, 0.0110, 0.0024), (1.40, 0.0050, 0.0014), (1.46, -0.0010, 0.0005)):
                x, w = c * length * u, d * length * u
                rings.append([(x - d * r * math.cos(t), y + r * math.sin(t), z + w + c * r * math.cos(t))
                              for t in (math.tau * k / 7 for k in range(7))])
            add_loft_to_bm(bm, rings, uv, (0, 1), (0, 1))


def foot_weights(p):
    tag = "l" if p[2] < 0 else "r"
    if p[1] > 0.020 and abs(p[0]) < 0.024 and p[1] > 0.024:
        w = step((0.036 - p[1]) / 0.012)
        return {J[f"leg_{tag}_tarsus"]: 1 - w, J[f"leg_{tag}_foot"]: w}
    w = step((p[0] - 0.012) / 0.014)
    return {J[f"leg_{tag}_foot"]: 1 - w, J[f"leg_{tag}_toes"]: w}


def bill(bm, uv):
    rows = [(0.240, 0.302, 0.0165, 0.0150), (0.255, 0.301, 0.0140, 0.0118), (0.267, 0.298, 0.0112, 0.0085),
            (0.276, 0.292, 0.0078, 0.0058), (0.2800, 0.284, 0.0046, 0.0036), (0.2800, 0.276, 0.0010, 0.0010)]
    tube(bm, uv, rows, 16, 12)


def jaw(bm, uv):
    tube(bm, uv, [(0.238, 0.288, 0.0068, 0.0110), (0.258, 0.285, 0.0050, 0.0075), (0.272, 0.283, 0.0020, 0.0030)], 8, 10)


def eyes(bm, uv):
    for s in SIDES.values():
        add_ellipsoid_to_bm(bm, (0.2275, 0.3095, s * 0.0335), (0.0104, 0.0100, 0.0062), u_seg=12, v_seg=8)


def arm(tag, side):
    """The fleshed leading edge from shoulder to hand, wrapped in small coverts."""
    line = [REST[f"wing_{tag}_{b}"] for b in ("arm", "forearm", "hand")]
    tip = tuple(np.array(line[2]) + (np.array(FEATHERS[f"wing_{tag}_primary_10"][3]) - line[2]) * 1.05)
    knots = np.array([(0.075, 0.272, side * 0.020), line[0], line[1], line[2], tip])
    # chord ahead of and behind the bone, and thickness, at each knot
    shape = np.array([(0.050, 0.120, 0.034), (0.034, 0.105, 0.030), (0.052, 0.062, 0.022), (0.016, 0.074, 0.017), (0.006, 0.030, 0.008)])

    def build(bm, uv):
        rings = []
        for u in np.linspace(0, 4, 26):
            i = min(int(u), 3)
            f = step(u - i)
            c = knots[i] + (knots[i + 1] - knots[i]) * (u - i)
            lead, trail, thick = shape[i] + (shape[i + 1] - shape[i]) * f
            ring = []
            for k in range(16):
                a = math.tau * k / 16
                t = 0.5 * (1 - math.cos(a))
                section = thick * 1.5 * math.sqrt(t) * (1 - t) ** 0.8 + 0.0010
                ring.append((c[0] + lead - (lead + trail) * t, c[1] + math.copysign(section, math.sin(a) + 1e-9) * (1.0 if math.sin(a) >= 0 else 0.55)
                             + 0.10 * thick * math.sin(math.pi * t), c[2]))
            rings.append(ring)
        add_loft_to_bm(bm, rings, uv, (0, 1), (0, 1))

    def weights(p):
        z = abs(p[2])
        root = 1 - step((z - 0.020) / 0.030)
        elbow = step((z - abs(line[1][2]) + 0.022) / 0.044)
        wrist = step((z - abs(line[2][2]) + 0.020) / 0.036)
        return {J["chest"]: root, J[f"wing_{tag}_arm"]: (1 - root) * (1 - elbow),
                J[f"wing_{tag}_forearm"]: (1 - root) * elbow * (1 - wrist), J[f"wing_{tag}_hand"]: (1 - root) * elbow * wrist}
    return build_part_object(f"arm_{tag}", build, subsurf_levels=0), weights


def blade(name, joint, layer):
    kind, index, side, at, along, length = FEATHERS[joint]
    at, along = np.array(at), np.array(along)
    across = np.cross(along, (0, 1, 0))
    width = dict(primary=0.0235, secondary=0.0250, tertial=0.0270, tail=0.0195)[kind]
    fingered = kind == "primary" and index >= 5
    share, rise = 1.0, 0.0
    if layer:
        share = dict(primary=0.40, secondary=0.50, tertial=0.55, tail=0.42)[kind]
        rise = 0.0042 * layer
        width *= 1.05
        fingered = False

    def outline(v):
        w = min(1.0, 0.35 + 3.2 * v) if v < 0.25 else 1.0
        if fingered:
            w *= 1 - 0.46 * step((v - 0.42) / 0.20)
        blunt = 0.90 if kind in ("secondary", "tail", "tertial") else 0.82
        return w * (1.0 if v < blunt else math.sqrt(max(0.0, 1 - ((v - blunt) / (1 - blunt)) ** 2)) + 0.03)

    root = at - along * 0.010 + np.array((0, rise, 0))
    tip = at + along * length * share + np.array((0, rise * 0.45, 0))

    def build(bm, uv):
        leaf(bm, uv, tuple(root), tuple(tip), tuple(across), width, 0.0032, 0.0009, 9 if layer else 11, 3, outline=outline)
    return build_part_object(name, build, subsurf_levels=0), dict(
        kind=kind, index=index, root=root, along=along, length=length * share + 0.010, across=across, layer=layer, width=width)


UMBER, SOOT, STRAW, WHITE = (0.330, 0.245, 0.175), (0.170, 0.125, 0.095), (0.640, 0.520, 0.385), (0.880, 0.840, 0.765)
RUFOUS = (0.640, 0.325, 0.175)


def paint(meta):
    index = {m["part"]: m for m in meta if "part" in m}

    def colour(p, n, part, light):
        x, y, z = p.T
        c = np.zeros((len(p), 3))
        tuft = cloud(p * [60, 90, 90] + 5, 3)
        flake = noise(p * [95, 150, 150])
        b = part == 0
        q, m = p[b], n[b]
        up = ramp(m[:, 1] + 0.25 * (tuft[b] - 0.5), -0.25, 0.20)
        back = blend(np.tile(np.array(UMBER), (len(q), 1)), SOOT, ramp(flake[b], 0.35, 0.75) * 0.6)
        back = blend(back, STRAW, ramp(tuft[b], 0.62, 0.80) * 0.45)
        front = np.tile(np.array(WHITE), (len(q), 1))
        # A band of dark streaks across the belly, the red-tail's mark.
        belly = np.exp(-((q[:, 0] - 0.005) / 0.045) ** 2)
        streak = ramp(noise(q * [42, 190, 190] + 2), 0.50, 0.68)
        front = blend(front, UMBER, streak * np.clip(belly * 1.1 + 0.10, 0, 1) * 0.9)
        front = blend(front, STRAW, ramp(q[:, 0], 0.07, 0.13) * 0.55 * ramp(tuft[b], 0.3, 0.6))
        shank = ramp(-q[:, 1], -0.195, -0.165)
        front = blend(front, STRAW, shank * 0.6)
        body_ = front + (back - front) * (up * (1 - shank))[:, None]
        head = ramp(q[:, 0], 0.135, 0.180)
        crown = blend(np.tile(np.array(UMBER) * 1.05, (len(q), 1)), SOOT, streak * 0.5)
        chin = ramp(-m[:, 1], 0.35, 0.75) * 0.75
        crown = blend(crown, WHITE, chin)
        brow = np.exp(-(((q[:, 0] - 0.232) / 0.016) ** 2 + ((q[:, 1] - 0.308) / 0.012) ** 2))
        crown = blend(crown, SOOT, brow * 0.6)
        c[b] = body_ + (crown - body_) * head[:, None]
        for i in (1,):  # feet
            f = part == i
            q = p[f]
            horn = ramp(np.hypot(q[:, 0], np.abs(q[:, 2]) - 0.040), 0.0, 1.0) * 0
            reach = np.hypot(q[:, 0], np.abs(q[:, 2]) - 0.040)
            talon = np.where(q[:, 0] < 0, ramp(reach, 0.030, 0.034), ramp(reach, 0.0425, 0.052)) * (q[:, 1] < 0.03)
            scale = 0.86 + 0.28 * noise(q * [120, 330, 160])
            c[f] = blend(np.array((0.800, 0.630, 0.230)) * scale[:, None], (0.070, 0.062, 0.060), np.maximum(talon, horn))
        f = part == 2  # bill
        cere = ramp(-p[f][:, 0], -0.268, -0.262)
        c[f] = blend(np.tile(np.array((0.095, 0.092, 0.100)), (f.sum(), 1)), (0.790, 0.660, 0.260), cere)
        f = part == 3
        c[f] = blend(np.tile(np.array((0.120, 0.112, 0.110)), (f.sum(), 1)), (0.720, 0.600, 0.260), ramp(-p[f][:, 0], -0.252, -0.244))
        f = part == 4
        iris = ramp(np.hypot(p[f][:, 0] - 0.2275, p[f][:, 1] - 0.3095), 0.0052, 0.0062)
        c[f] = blend(np.tile(np.array((0.030, 0.022, 0.018)), (f.sum(), 1)), (0.420, 0.270, 0.100), iris)
        for side_part in (5, 6):  # the arm's small coverts
            f = part == side_part
            q, m = p[f], n[f]
            scale_ = ramp(noise(q * [120, 40, 150] + 11), 0.35, 0.75)
            top = blend(np.tile(np.array(UMBER), (len(q), 1)), SOOT, scale_ * 0.55)
            top = blend(top, STRAW, ramp(tuft[f], 0.60, 0.78) * 0.5)
            under = blend(np.tile(np.array(WHITE) * 0.96, (len(q), 1)), STRAW, ramp(tuft[f], 0.4, 0.7) * 0.6)
            # The dark bar along the leading edge of the inner wing, seen from below.
            under = blend(under, UMBER, ramp(q[:, 0], 0.085, 0.110) * ramp(-np.abs(q[:, 2]), -0.265, -0.225) * 0.9)
            c[f] = under + (top - under) * ramp(m[:, 1], -0.15, 0.15)[:, None]
        for i, m_ in index.items():
            f = part == i
            if not f.any():
                continue
            q, m = p[f], n[f]
            r = q - m_["root"]
            u = np.clip(r @ m_["along"] / m_["length"], 0, 1)
            a = r @ m_["across"] / m_["width"]
            top = ramp(m[:, 1], -0.10, 0.10)
            barb = 0.90 + 0.20 * noise(np.stack([u * 9 + np.abs(a) * 5, a * 26, np.full_like(u, i * 3.1)], -1))
            shaft = np.exp(-(a / 0.055) ** 2)
            if m_["kind"] == "tail":
                over = np.tile(np.array(RUFOUS), (len(q), 1))
                over = blend(over, SOOT, np.exp(-((u - 0.905) / 0.022) ** 2) * 0.9)
                over = blend(over, WHITE, ramp(u, 0.945, 0.975) * 0.8)
                over = blend(over, UMBER, ramp(-u, -0.25, -0.05) * 0.6)
                below = blend(np.tile(np.array((0.800, 0.660, 0.560)), (len(q), 1)), SOOT, np.exp(-((u - 0.905) / 0.022) ** 2) * 0.45)
            else:
                outer = m_["kind"] == "primary"
                bars = ramp(np.sin(u * m_["length"] * 270 + 0.7 * np.abs(a)), 0.15, 0.80)
                over = blend(np.tile(np.array(UMBER) * 0.95, (len(q), 1)), SOOT, bars * 0.55)
                over = blend(over, SOOT, ramp(u, 0.60, 0.95) * (0.85 if outer else 0.45))
                over = blend(over, STRAW, ramp(u, 0.955, 0.99) * (0.0 if outer else 0.7))
                below = blend(np.tile(np.array(WHITE) * 0.93, (len(q), 1)), UMBER, bars * 0.42)
                below = blend(below, SOOT, ramp(u, 0.90, 0.955) * 0.9)
                if outer:
                    below = blend(below, SOOT, ramp(u, 0.62, 0.80) * 0.88 * (m_["index"] >= 4))
                if m_["layer"]:
                    over = blend(np.tile(np.array(UMBER) * 1.02, (len(q), 1)), SOOT, ramp(u, 0.45, 0.80) * 0.5)
                    over = blend(over, STRAW, ramp(u, 0.90, 0.97) * 0.75)
                    below = blend(np.tile(np.array(WHITE), (len(q), 1)), STRAW, ramp(u, 0.75, 0.95) * 0.5)
            shade = below + (over - below) * top[:, None]
            shade = blend(shade, SOOT, shaft * 0.35 * (1 - m_["layer"] ** 2))
            edge = ramp(np.abs(a), 0.62, 1.0)
            c[f] = shade * (barb * (1 - 0.16 * edge))[:, None]
        c *= (0.60 + 0.40 * ramp(light, 0.05, 0.70))[:, None]
        c *= (0.93 + 0.14 * tuft)[:, None]
        return c
    return colour


def skin(name="hawk"):
    head = lambda _p: {J["head"]: 1.0}
    parts = [
        (body(), body_weights, 8, None), (build_part_object("feet", feet, subsurf_levels=0), foot_weights, 0, None),
        (build_part_object("bill", bill, subsurf_levels=0), head, 0, None),
        (build_part_object("jaw", jaw, subsurf_levels=0), lambda _p: {J["beak"]: 1.0}, 0, None),
        (build_part_object("eyes", eyes, subsurf_levels=0), head, 0, None)]
    for tag, side in SIDES.items():
        obj, weights = arm(tag, side)
        parts.append((obj, weights, 4, None))
    meta = []
    for joint in FEATHERS:
        for layer in (0, 1, -1):
            if FEATHERS[joint][0] == "tertial" and layer == -1:
                continue
            obj, m = blade(f"{joint}_{layer}", joint, layer)
            m["part"] = len(parts)
            meta.append(m)
            parts.append((obj, (lambda _p, j=J[joint]: {j: 1.0}), 0, None))
    return Skin(name, parts, SKELETON.source(), margin=0.0015), paint(meta)
