"""The buck's and the hind's skins on the deer's one skeleton: form, weights and coat."""
import math

import numpy as np

import deer_form
from deer_form import TORSO
from deer_motion import REST, SIDE, SKELETON
from sculpt import (Skin, add_ellipsoid_to_bm, add_loft_to_bm, blend, build_part_object, cloud, leaf,
                     noise, ramp, spline, step, tine, tube)

J = SKELETON.index
BODY, EYES, EARS_L, EARS_R, TAIL, HOOVES, HORNS = range(7)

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


EYE = (0.7345, 1.2535, 0.0400)


def eyes(bm, uv):
    for s in (-1, 1):
        add_ellipsoid_to_bm(bm, EYE[:2] + (s * EYE[2],), (0.0175, 0.0152, 0.0130), rot_z=-0.35, u_seg=20, v_seg=14)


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


# Winter colours, sRGB: grey-brown over the back, warmer down the flank and legs, white below.
WHITE, SAND, TAN, BROWN, DARK, BLACK = ((0.80, 0.765, 0.71), (0.600, 0.500, 0.395), (0.500, 0.380, 0.270),
                                        (0.405, 0.315, 0.235), (0.245, 0.185, 0.140), (0.075, 0.062, 0.056))
NECK = np.array((0.565, 0.825))
HAIR_ROOM = 0.75


def places(p):
    """What part of the animal each point is on, each from 0 to 1: leg, neck, head."""
    x, y, _ = p.T
    leg = np.maximum(ramp(-y, -0.66, -0.52), 0)
    along = (x - 0.36) * NECK[0] + (y - 0.80) * NECK[1]
    neck = ramp(along, 0.02, 0.14) * ramp(x, 0.30, 0.42)
    head = ramp(along, 0.42, 0.50) * ramp(x, 0.62, 0.68)
    return leg, neck, head


def lie(p, n):
    """The way the hair lies: back along the trunk, down the shoulder, haunch and legs, down the
    neck, and from the nose up over the face."""
    x, y, z = p.T
    leg, neck, head = places(p)
    limb = np.maximum(np.exp(-((x - 0.27) / 0.12) ** 2), ramp(-x, 0.24, 0.42)) * ramp(-y, -0.90, -0.62) * (1 - neck)
    rump = ramp(-x, 0.46, 0.58)
    down = np.clip(np.maximum(np.maximum(leg, limb * 0.75), rump * 0.8), 0, 1)
    way = np.stack([-(1 - down) - 0.10, -0.22 - down, 0.10 * np.sign(z) * (1 - down)], 1)
    way = way * (1 - neck)[:, None] + np.array((-0.62, -0.78, 0.0)) * neck[:, None]
    way = way * (1 - head)[:, None] + np.array((-0.88, 0.40, 0.0)) * head[:, None]
    return way / np.maximum(np.linalg.norm(way, axis=1, keepdims=True), 1e-9)


def blade(buck):
    """How the fur grows. Long over the rump, brisket and the buck's neck, close on the legs, and none
    on the face, where the paint does the work."""
    def grow(p, n, part):
        x, y, z = p.T
        leg, neck, head = places(p)
        low = ramp(-y, -0.46, -0.36)
        belly = ramp(-n[:, 1], 0.2, 0.8) * (1 - leg) * (1 - neck)
        rump = ramp(-x, 0.50, 0.58) * (1 - leg)
        haunch = np.exp(-(((x + 0.33) / 0.12) ** 2 + ((y - 0.68) / 0.14) ** 2))
        length = 0.024 + 0.010 * belly + 0.016 * rump + (0.009 if buck else 0.002) * neck * (1 - head)
        length = length * (1 - leg) + (0.015 * (1 - low) + 0.0085 * low) * leg
        length = length * (1 - head) + 0.010 * head
        width = (0.0056 - 0.0010 * neck) * (1 - leg) + (0.0042 - 0.0008 * low) * leg
        width = width * (1 - head) + 0.0036 * head
        stand = 0.24 + 0.10 * rump + 0.10 * belly + 0.02 * neck - 0.06 * leg + 0.12 * haunch - 0.06 * head
        face = ramp(x, 0.600, 0.665) * (y > 1.0)
        thick = (1 + 0.5 * leg + 0.5 * neck) * (1 - face) * (y > 0.105) * (part == BODY)
        # The tail is a brush, and its fringe spreads.
        t = part == TAIL
        length = np.where(t, 0.045, length)
        width = np.where(t, 0.0065, width)
        stand = np.where(t, 0.30, stand)
        thick = np.where(t, 2.2, thick)
        way = lie(p, n)
        way[t] = (-0.10, -1.0, 0.0)
        return thick, way, length, width, stand
    return grow


def coat(buck, form):
    top = spline([(x, t, 0, 0) for x, t, _, _ in TORSO], 80)
    low = spline([(x, b, 0, 0) for x, _, b, _ in TORSO], 80)
    curve = form.bend()

    def paint(p, n, part, light):
        x, y, z = p.T
        side = np.abs(z)
        back = np.interp(x, top[:, 0], top[:, 1])
        belly = np.interp(x, low[:, 0], low[:, 1])
        leg, neck, head = places(p)
        # Hair in locks: noise drawn out along the way it lies.
        way = lie(p, n)
        across = np.cross(n, way)
        locks = lambda long, thin: np.stack([(p * way).sum(1) * long, (p * across).sum(1) * thin, y * 9 + x * 7], 1)
        hair = 0.45 * noise(locks(26, 150)) + 0.35 * noise(locks(48, 330) + 7) + 0.20 * noise(locks(90, 620) + 3)
        tuft = cloud(p * [11, 15, 13] + 3, 4)
        ragged = 0.075 * (hair - 0.5) + 0.05 * (tuft - 0.5)
        height = np.clip((y - belly) / np.maximum(back - belly, 1e-3), 0, 1.05) + ragged * 1.3

        c = np.tile(np.array(TAN), (len(p), 1))
        trunk = (1 - neck) * (1 - leg)
        c = blend(c, BROWN, ramp(height, 0.34, 0.74) * trunk)
        c = blend(c, DARK, ramp(height, 0.76, 1.02) * trunk * ramp(-x, -0.46, -0.30) * 0.72)
        c = blend(c, SAND, ramp(-height, -0.34, -0.12) * trunk * 0.62)
        # The neck greys towards the head, dark along its crest and pale down the throat.
        over = -(x - 0.36) * NECK[1] + (y - 0.80) * NECK[0] + ragged * 0.35
        c = blend(c, BROWN, neck * (1 - head) * 0.72)
        c = blend(c, DARK, neck * ramp(over, 0.030, 0.085) * 0.60)
        c = blend(c, SAND, neck * ramp(-over, 0.020, 0.075) * (1 - head) * 0.55)
        # Shoulder and haunch carry a darker saddle that fades down the leg; shins darken in front.
        c = blend(c, BROWN, leg * ramp(y + ragged * 0.5, 0.40, 0.56) * 0.55)
        c = blend(c, DARK, leg * ramp(n[:, 0], 0.25, 0.85) * ramp(-y, -0.44, -0.30) * 0.38)
        c = blend(c, DARK, ramp(-y - ragged * 0.2, -0.135, -0.075) * 0.62)
        gland = np.exp(-(((x + 0.445) / 0.020) ** 2 + ((y - 0.425) / 0.030) ** 2)) * ramp(-side, -0.105, -0.095)
        c = blend(c, DARK, gland * 0.7)
        # White belly, inner legs, rump under the tail, and a soft bib below the chin.
        under = ramp(-n[:, 1] + ragged * 1.4, 0.18, 0.78) * ramp(-height, -0.30, -0.06) * (1 - leg) * ramp(x, -0.20, -0.04)
        c = blend(c, WHITE, np.clip(under, 0, 1) * 0.92)
        inner = ramp(-n[:, 2] * np.sign(z) + ragged, 0.15, 0.80) * ramp(y, 0.36, 0.62) * leg * ramp(-np.abs(n[:, 0]), -0.75, -0.25)
        c = blend(c, WHITE, inner * 0.72)
        rump = ramp(-x + ragged * 0.5, 0.548, 0.592) * ramp(y + ragged * 0.4, 0.68, 0.76) * ramp(-side + ragged * 0.4, -0.085, -0.045)
        c = blend(c, WHITE, rump * 0.95)
        along = (x - 0.36) * NECK[0] + (y - 0.80) * NECK[1]
        bib = ramp(-over + ragged * 0.55, 0.036, 0.066) * ramp(along + ragged * 0.9, 0.235, 0.325) * ramp(-side + ragged * 0.3, -0.050, -0.022)
        c = blend(c, WHITE, np.clip(bib, 0, 1) * (1 - head) * 0.88)
        # The face: grey-brown, darker from brow to nose, a pale ring at the eye, a pale muzzle edge.
        line = 1.133 - 0.50 * (x - 0.83)
        muzzle = (x - 0.79) * 0.88 - (y - 1.205) * 0.47 + ragged * 0.16
        c = blend(c, (0.445, 0.355, 0.270), head * 0.70)
        c = blend(c, DARK, head * ramp(n[:, 1] + ragged, 0.35, 0.90) * 0.55)
        c = blend(c, SAND, head * ramp(-n[:, 1] + ragged, 0.10, 0.70) * 0.55)
        eye = lambda a, b: ((x - EYE[0]) / a) ** 2 + ((y - EYE[1]) / b) ** 2
        c = blend(c, (0.66, 0.58, 0.48), np.exp(-(eye(0.034, 0.028) - 0.75) ** 2 * 2.6) * (side > 0.026) * head * 0.55)
        c = blend(c, BLACK, np.exp(-eye(0.0225, 0.0185) ** 3) * (side > 0.028) * 0.92)
        tear = np.exp(-(((x - 0.762) * 0.86 - (y - 1.236) * 0.5) / 0.014) ** 2 - (((x - 0.762) * 0.5 + (y - 1.236) * 0.86) / 0.0045) ** 2)
        c = blend(c, BLACK, tear * (side > 0.02) * 0.75)
        c = blend(c, WHITE, np.exp(-((muzzle - 0.112) / 0.0125) ** 2) * (x > 0.80) * (0.34 + 0.5 * hair) * 0.62)
        c = blend(c, WHITE, ramp(-(y - line), -0.003, 0.008) * ramp(x, 0.70, 0.79) * (y > 1.05) * 0.80)
        c = blend(c, BLACK, np.exp(-((y - line) / 0.0036) ** 2) * ramp(x, 0.82, 0.86) * (y > 1.05) * 0.85)
        patch = np.exp(-((muzzle - 0.100) / 0.010) ** 2) * ramp(-(y - line), -0.020, -0.004) * (x > 0.80)
        c = blend(c, DARK, patch * 0.7)
        nose = ramp(muzzle, 0.133, 0.141) * ramp(y - line, 0.0, 0.006)
        c = blend(c, BLACK, nose)
        wet = nose > 0.5

        # Light catches the raised muscle and settles in the folds, under locks of hair.
        body = part == BODY
        swell = np.zeros(len(p))
        swell[body] = np.clip(form.sample(curve, p[body]) / 0.0016, -1, 1)
        fur = (1 + 0.46 * (hair - 0.5) + 0.34 * (tuft - 0.5)) * (1 + 0.16 * swell)
        c = c * np.where(wet, 1, fur)[:, None]

        horn = part == HORNS
        if horn.any():
            q = p[horn]
            tip = ramp(q[:, 1], 1.36, 1.60)[:, None]
            grain = (0.70 + 0.60 * cloud(q * [70, 22, 70], 3))[:, None]
            c[horn] = (np.array((0.300, 0.225, 0.155)) * (1 - tip) + np.array((0.66, 0.585, 0.47)) * tip) * grain
        for index, s in ((EARS_L, -1), (EARS_R, 1)):
            e = part == index
            if e.any():
                q, m = p[e], n[e]
                inside = ramp(m[:, 0] * 0.80 - m[:, 1] * 0.25 + m[:, 2] * s * 0.35, 0.05, 0.40)
                strand = 1 + 0.55 * (noise(q * [190, 50, 190]) - 0.5)
                far = ramp(np.linalg.norm(q - [0.640, 1.288, s * 0.040], axis=1), 0.085, 0.150)
                centre = np.linalg.norm(np.cross(q - [0.640, 1.288, s * 0.040], np.array((-0.052, 0.104, s * 0.108)) / 0.159), axis=1)
                outer = blend(np.tile(np.array(BROWN) * 0.95, (len(q), 1)), DARK, far * 0.8)
                pale = blend(np.tile(np.array((0.62, 0.53, 0.45)), (len(q), 1)), (0.40, 0.30, 0.25), ramp(-centre, -0.014, 0.0) * 0.75)
                pale = blend(pale, DARK, np.maximum(far * 0.75, ramp(centre, 0.022, 0.031) * 0.8))
                c[e] = blend(outer, pale, inside) * strand[:, None]
        t = part == TAIL
        if t.any():
            q, m = p[t], n[t]
            white = np.maximum(ramp(m[:, 0], 0.05, 0.40), ramp(np.abs(q[:, 2]), 0.022, 0.032))
            c[t] = blend(np.tile(np.array(BROWN) * 0.85, (len(q), 1)), (0.87, 0.84, 0.79), white) \
                * (1 + 0.40 * (noise(q * [200, 40, 200]) - 0.5))[:, None]
        c *= (0.42 + 0.58 * ramp(light, 0.08, 0.80))[:, None]
        # Winter hair is grey in the sun: hold the colour back, most of all over the back.
        over = body * trunk * ramp(height, 0.45, 0.98)
        grey = (c @ np.array((0.30, 0.59, 0.11)))[:, None]
        c = (grey + (c - grey) * (0.80 - 0.14 * over)[:, None]) * (0.86 - 0.22 * over)[:, None]
        # The eye: deep brown round a black pupil, the sky on its upper curve, a wet edge below.
        e = part == EYES
        if e.any():
            q, m = p[e], n[e]
            s = np.sign(q[:, 2])
            iris = np.array((0.105, 0.062, 0.038)) * (0.7 + 0.6 * ramp(-m[:, 1], -0.5, 0.8))[:, None]
            pupil = np.exp(-(((q[:, 0] - EYE[0]) / 0.0095) ** 2 + ((q[:, 1] - EYE[1]) / 0.0058) ** 2) ** 2)
            c[e] = blend(iris, (0.012, 0.010, 0.010), pupil)
            up = np.array((0.42, 0.66, 0.0)) + np.stack([0 * s, 0 * s, 0.62 * s], 1)
            c[e] = blend(c[e], (0.93, 0.96, 1.0), ramp((m * up / np.linalg.norm(up[0])).sum(1), 0.945, 0.975))
            c[e] = blend(c[e], (0.30, 0.36, 0.44), ramp(m[:, 1], 0.45, 0.95) * 0.45)
        c[part == HOOVES] = np.array((0.105, 0.090, 0.080)) * (0.7 + 0.6 * noise(p[part == HOOVES] * [60, 200, 60]))[:, None]
        return c
    return paint


FACES, BLADES = 24000, 30720


def skin(name, buck):
    """The bound skin and the painter of its coat."""
    only = lambda joint: (lambda _p: {J[joint]: 1.0})
    whole, form = deer_form.mesh("coat", buck, FACES)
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
    made = Skin(name, parts, SKELETON.source(), room=HAIR_ROOM)
    # The form knows its own slope better than its thinned mesh does.
    body = np.array(made.part) == BODY
    made.normal[body] = form.normals(made.co[body])
    made.grow(BLADES, blade(buck), HAIR_ROOM)
    return made, coat(buck, form)
