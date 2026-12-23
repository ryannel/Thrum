"""The deer's skeleton and every clip of its rig, as code: the editable master of its motion.

A pose is a posture (the body, neck, head, ears and tail) over four hoof targets, with every leg
solved to its hoof. A hoof on the ground is exactly still, or in a gait slides back at exactly the
gait's speed, so the cooker finds each contact and stride itself.
"""
import math

from rig import (Pose, Skeleton, Y, Z, add, angle, bump, dot, ease, lerp, mul, plane, pyr, qinv, qmul,
                 qrot, smooth, soft_limit, sub, track, turn, unit)

TAGS = ("fl", "fr", "bl", "br")
SIDE = dict(fl=-1, fr=1, bl=-1, br=1)
HOOVES = dict(fl="fore-left", fr="fore-right", bl="hind-left", br="hind-right")

JOINTS = [
    ("root", None, (0.0, 0.0, 0.0)),
    ("pelvis", "root", (-0.34, 0.86, 0.0)),
    ("spine", "pelvis", (-0.08, 0.84, 0.0)),
    ("chest", "spine", (0.20, 0.82, 0.0)),
    ("neck_base", "chest", (0.40, 0.81, 0.0)),
    ("neck_mid", "neck_base", (0.55, 1.02, 0.0)),
    ("head", "neck_mid", (0.665, 1.235, 0.0)),
    ("jaw", "head", (0.705, 1.175, 0.0)),
    ("ear_l", "head", (0.640, 1.295, -0.045)),
    ("ear_r", "head", (0.640, 1.295, 0.045)),
    ("tail", "pelvis", (-0.555, 0.895, 0.0)),
]
for _tag in ("fl", "fr"):
    _z = SIDE[_tag] * 0.095
    JOINTS += [
        (f"leg_{_tag}_upper", "chest", (0.315, 0.740, _z)),
        (f"leg_{_tag}_lower", f"leg_{_tag}_upper", (0.322, 0.385, _z)),
        (f"leg_{_tag}_pastern", f"leg_{_tag}_lower", (0.315, 0.100, _z)),
        (f"leg_{_tag}_hoof", f"leg_{_tag}_pastern", (0.342, 0.040, _z)),
    ]
for _tag in ("bl", "br"):
    _z = SIDE[_tag] * 0.105
    JOINTS += [
        (f"leg_{_tag}_hip", "pelvis", (-0.375, 0.800, _z)),
        (f"leg_{_tag}_stifle", f"leg_{_tag}_hip", (-0.235, 0.605, _z)),
        (f"leg_{_tag}_hock", f"leg_{_tag}_stifle", (-0.465, 0.430, _z)),
        (f"leg_{_tag}_pastern", f"leg_{_tag}_hock", (-0.415, 0.100, _z)),
        (f"leg_{_tag}_hoof", f"leg_{_tag}_pastern", (-0.386, 0.040, _z)),
    ]
# A muscle joint in each haunch, on no leg chain, keeps the thigh full when the leg folds under it.
for _tag in ("bl", "br"):
    JOINTS.append((f"leg_{_tag}_haunch", f"leg_{_tag}_hip", (-0.345, 0.690, SIDE[_tag] * 0.110)))
SKELETON = Skeleton(JOINTS)
REST = dict(zip(SKELETON.names, SKELETON.world))
FETLOCK = {tag: REST[f"leg_{tag}_pastern"] for tag in TAGS}
CHAINS = dict(
    fl=["leg_fl_upper", "leg_fl_lower", "leg_fl_pastern"],
    fr=["leg_fr_upper", "leg_fr_lower", "leg_fr_pastern"],
    bl=["leg_bl_hip", "leg_bl_stifle", "leg_bl_hock", "leg_bl_pastern"],
    br=["leg_br_hip", "leg_br_stifle", "leg_br_hock", "leg_br_pastern"],
)
# The lips, from the head joint in the head's frame.
LIPS = (0.262, -0.098, 0.0)

POSTURE = dict(
    x=0.0, y=0.0, z=0.0, pitch=0.0, yaw=0.0, roll=0.0,  # the pelvis, from its rest
    spine=0.0, spine_yaw=0.0, chest=0.0, chest_yaw=0.0,
    sink=0.0,  # the chest sinks this far between the shoulder blades
    brace=0.0,  # the forelegs prop the shoulders up, straight
    splay=0.0,  # the hind legs lie out beside the belly
    neck=0.0, neck_yaw=0.0, mid=0.0, mid_yaw=0.0, head=0.0, head_yaw=0.0, head_roll=0.0,
    jaw=0.0, ear_l=0.0, ear_r=0.0, ear_l_yaw=0.0, ear_r_yaw=0.0, tail=0.0, tail_yaw=0.0,
)


def posture(**values):
    assert not set(values) - set(POSTURE), set(values) - set(POSTURE)
    return {**POSTURE, **values}


def mix(a, b, w):
    return {k: lerp(a[k], b[k], w) for k in a}


def two_bone(d, a, b):
    """Angles at the top and the lower end of a two-bone leg that spans `d`, from straight."""
    d = max(abs(a - b) + 1e-4, min(a + b - 1e-5, d))
    top = math.acos(max(-1, min(1, (a * a + d * d - b * b) / (2 * a * d))))
    low = math.pi - math.acos(max(-1, min(1, (a * a + b * b - d * d) / (2 * a * b))))
    return top, low


def fore_leg(pose, tag, target, brace, _splay):
    """A foreleg to its hoof. `brace` holds it straight under load, as a deer's is from the landing
    until the heel lifts: the shoulder, slung in muscle, gives the difference and not the knee."""
    upper, lower, pastern = CHAINS[tag]
    chest, chest_q = pose.world("chest")
    forward = qrot(chest_q, (1, 0, 0))
    u = sub(REST[lower], REST[upper])
    v = sub(REST[pastern], REST[lower])
    a, b = math.sqrt(dot(u, u)), math.sqrt(dot(v, v))
    # The blade glides over the ribs with the stride, and gives when the leg is straight.
    home = pose.world(upper)[0]
    ahead = target[0] - FETLOCK[tag][0]
    glide = 0.090 * math.tanh(ahead / 0.28)
    top = add(home, mul(forward, glide))
    to = sub(target, top)
    d = math.sqrt(dot(to, to))
    most = 0.997 * (a + b)
    held = lerp(soft_limit(d, most), 0.9985 * (a + b), brace)
    top = add(top, mul(to, (d - held) / d))
    i = SKELETON.index[upper]
    pose.t[i] = qrot(qinv(chest_q), sub(top, chest))
    at_top, at_knee = two_bone(held, a, b)
    base = plane(unit(to), forward)
    pose.aim(upper, qmul(base, turn(Z, at_top - angle(u))))
    pose.aim(lower, qmul(base, turn(Z, at_top - at_knee - angle(v))))
    return abs(d - held) * (1 - brace)


_F, _T, _M = (sub(REST[f"leg_br_{b}"], REST[f"leg_br_{a}"])
              for a, b in (("hip", "stifle"), ("stifle", "hock"), ("hock", "pastern")))


def hind_span(flex):
    """The hip-to-fetlock vector, in the thigh's frame, when stifle and hock flex together."""
    return add(add(_F, qrot(turn(Z, -flex), _T)), qrot(turn(Z, 0.06 * flex), _M))


FLEX = (-0.62, 1.62)


def hind_leg(pose, tag, target, _brace, splay):
    hip, stifle, hock, _ = CHAINS[tag]
    pelvis_q = pose.world("pelvis")[1]
    pose.set(f"leg_{tag}_hip", shift=(0, 0, SIDE[tag] * 0.045 * splay))
    forward = qrot(pelvis_q, unit((1, 0, SIDE[tag] * 0.42 * splay)))
    top = pose.world(hip)[0]
    to = sub(target, top)
    d = math.sqrt(dot(to, to))
    low, high = FLEX
    span = lambda f: math.sqrt(dot(hind_span(f), hind_span(f)))
    held = soft_limit(d, span(low) - 0.004)
    held = max(held, span(high))
    for _ in range(48):
        middle = (low + high) / 2
        if span(middle) > held:
            low = middle
        else:
            high = middle
    flex = (low + high) / 2
    base = plane(unit(to), forward)
    lead = -angle(hind_span(flex))
    pose.aim(hip, qmul(base, turn(Z, lead)))
    pose.aim(stifle, qmul(base, turn(Z, lead - flex)))
    pose.aim(hock, qmul(base, turn(Z, lead + 0.06 * flex)))
    # Folded, the thigh is pressed out past the belly and back off the shin.
    full = smooth((flex - 0.35) / 1.0)
    pose.set(f"leg_{tag}_haunch", turn(Z, -0.30 * full), (0.010 * full, 0.015 * full, SIDE[tag] * 0.085 * full))
    return abs(d - held)


def solve(p, feet):
    """The pose of posture `p` over `feet`: each tag's fetlock position, pastern pitch, extra
    hoof pitch and, in a gait, how far the leg is braced, in the root's frame."""
    pose = Pose(SKELETON)
    pose.set("pelvis", pyr(p["pitch"], p["yaw"], p["roll"]), (p["x"], p["y"], p["z"]))
    pose.set("spine", pyr(p["spine"], p["spine_yaw"]))
    pose.set("chest", pyr(p["chest"], p["chest_yaw"]), (0, -p["sink"], 0))
    pose.set("neck_base", pyr(p["neck"], p["neck_yaw"]))
    pose.set("neck_mid", pyr(p["mid"], p["mid_yaw"]))
    pose.set("head", pyr(p["head"], p["head_yaw"], p["head_roll"]))
    pose.set("jaw", turn(Z, -p["jaw"]))
    pose.set("ear_l", pyr(p["ear_l"], p["ear_l_yaw"]))
    pose.set("ear_r", pyr(p["ear_r"], p["ear_r_yaw"]))
    pose.set("tail", pyr(p["tail"], p["tail_yaw"]))
    miss = 0.0
    for tag in TAGS:
        if tag[0] == "f":
            pose.set(f"leg_{tag}_upper", shift=(0, p["sink"], 0))
        target, pitch, hoof = feet[tag][:3]
        brace = max(p["brace"], *feet[tag][3:], 0.0)
        miss = max(miss, (fore_leg if tag[0] == "f" else hind_leg)(pose, tag, target, brace, p["splay"]))
        pose.aim(f"leg_{tag}_pastern", turn(Z, pitch))
        pose.set(f"leg_{tag}_hoof", turn(Z, hoof))
    solve.miss = max(solve.miss, miss)
    return pose


solve.miss = 0.0


def lips(pose):
    p, q = pose.world("head")
    return add(p, qrot(q, LIPS))


# Standing: the hooves a little apart, as a deer stops.
STAND = dict(fl=0.035, fr=-0.030, bl=-0.055, br=0.030)


def standing(tag):
    x, y, z = FETLOCK[tag]
    return (x + STAND[tag], y, z)


def stood():
    return {tag: (standing(tag), 0.0, 0.0) for tag in TAGS}


UP = posture(y=-0.004, neck=-0.02, mid=0.03, head=-0.02)


def idle(t, seconds):
    u = math.tau * t / seconds
    breath = math.sin(2 * u)
    flick = bump(t, 1.1, 0.16) - 0.6 * bump(t, 1.42, 0.16)
    other = bump(t, 3.0, 0.18) + 0.7 * bump(t, 3.35, 0.15)
    return solve(posture(
        y=-0.004 + 0.0016 * breath, z=0.006 * math.sin(u), roll=0.006 * math.sin(u),
        spine=0.004 * breath, chest=-0.003 * breath,
        neck=-0.02 + 0.018 * math.sin(u + 0.4), mid=0.03 - 0.012 * math.sin(u + 0.9),
        neck_yaw=0.035 * math.sin(u), mid_yaw=0.03 * math.sin(u - 0.2),
        head=-0.02 + 0.014 * math.sin(2 * u + 0.3), head_yaw=0.05 * math.sin(u - 0.5),
        ear_l_yaw=0.5 * flick, ear_r_yaw=-0.45 * other, ear_l=0.1 * flick, ear_r=0.08 * other,
        tail_yaw=0.35 * (bump(t, 2.1, 0.14) - bump(t, 2.33, 0.14) + 0.6 * bump(t, 2.55, 0.14)),
    ), stood())


class Gait:
    """An in-place gait. `land` is each hoof's landing in the cycle, `duty` its share on the ground."""

    def __init__(self, seconds, stride, duty, land, lift, fold, body, reach=(0, 0), snap=3, high=(0.44, 0.44)):
        self.seconds, self.stride, self.duty = seconds, stride, duty
        self.land, self.lift, self.fold, self.body = land, lift, fold, body
        # How far forward each pair works, how late in its swing a hoof turns back with the ground, and
        # when it reaches and leaves its full height.
        self.reach, self.snap, self.high = reach, snap, high

    def hoof(self, tag, phase):
        x, y, z = FETLOCK[tag]
        hind = tag[0] == "b"
        x += self.reach[hind]
        p = (phase - self.land[tag]) % 1
        sweep = self.stride * self.duty
        if p < self.duty:
            return (x + sweep * (0.5 - p / self.duty), y, z), 0.0, 0.0, 1.0
        u = (p - self.duty) / (1 - self.duty)
        # Leaves and lands at the speed of the ground, so neither end jerks.
        carry = -self.stride * (1 - self.duty)
        s, n = smooth(u), self.snap
        ahead = lerp(-sweep / 2, sweep / 2, s) + carry * (
            u * (1 - u) ** n * (1 + n * u) - (1 - u) * u ** n * (1 + n * (1 - u)))
        rise = self.lift[hind] * ease(u, 0, self.high[0]) * (1 - ease(u, self.high[1], 1))
        fold = self.fold[hind]
        early = math.sin(math.pi * min(1.0, u / 0.72)) ** 2
        late = bump(u, 0.86, 0.14)
        inward = -SIDE[tag] * 0.018 * math.sin(math.pi * u) ** 2
        return (x + ahead, y + rise, z + inward), -fold * early + 0.16 * late, -0.55 * fold * early, 1 - smooth(rise / 0.07)

    def at(self, t, _seconds):
        phase = t / self.seconds
        return solve(self.body(phase), {tag: self.hoof(tag, phase) for tag in TAGS})


def wave(phase, beats, peak):
    """A cosine with `beats` a cycle, one at `peak`."""
    return math.cos(math.tau * beats * (phase - peak))


def walk_body(p):
    # The head nods down as each foreleg takes the weight and the hips sway over the planted hind leg.
    nod = wave(p, 2, 0.34)
    return posture(
        y=-0.022 + 0.009 * wave(p, 2, 0.31), z=-0.012 * wave(p, 1, 0.31),
        roll=0.042 * wave(p, 1, 0.12), yaw=0.036 * wave(p, 1, 0.0), pitch=0.010 * wave(p, 2, 0.05),
        spine_yaw=-0.044 * wave(p, 1, 0.0), chest_yaw=-0.024 * wave(p, 1, 0.05),
        chest=-0.012 * wave(p, 2, 0.30), sink=0.006 * nod,
        neck=-0.13 - 0.040 * nod, mid=-0.03 + 0.012 * nod, head=0.12 + 0.034 * wave(p, 2, 0.40),
        neck_yaw=0.012 * wave(p, 1, 0.1),
        ear_l=0.05 * wave(p, 2, 0.5), ear_r=0.05 * wave(p, 2, 0.45), ear_l_yaw=0.10, ear_r_yaw=-0.10,
        tail=0.05 * wave(p, 2, 0.2), tail_yaw=0.10 * wave(p, 1, 0.2))


def trot_body(p):
    # Lowest as each diagonal pair takes the weight, highest in the suspension between.
    low = wave(p, 2, 0.17)
    return posture(
        y=-0.018 - 0.006 * low, pitch=0.012 * wave(p, 2, 0.02),
        roll=0.022 * wave(p, 1, 0.17), yaw=0.022 * wave(p, 1, 0.0), spine_yaw=-0.020 * wave(p, 1, 0.0),
        spine=-0.008 * low, chest=-0.008 * low,
        neck=0.04 - 0.025 * wave(p, 2, 0.22), mid=0.05 + 0.02 * wave(p, 2, 0.25),
        head=-0.08 + 0.018 * wave(p, 2, 0.28),
        ear_l=-0.12 + 0.05 * wave(p, 2, 0.3), ear_r=-0.12 + 0.05 * wave(p, 2, 0.3),
        ear_l_yaw=-0.25, ear_r_yaw=0.25, tail=-0.35 - 0.10 * wave(p, 2, 0.3))


def gallop_body(p):
    # The back rounds as the hind legs come through under the belly and straightens as they drive,
    # and the body rocks from the hind pair to the fore pair.
    gather = wave(p, 1, 0.96)
    rock = wave(p, 1, 0.22)
    height = -0.038 + 0.042 * wave(p, 1, 0.60)
    curl = 0.13 * gather
    return posture(
        x=0.020 * gather, y=height, pitch=0.048 * rock + curl,
        spine=-0.60 * curl - 0.03, chest=-0.55 * curl + 0.03,
        neck=-0.40 - 0.085 * rock, mid=-0.05 - 0.02 * rock, head=0.36 + 0.015 * rock,
        ear_l=-0.35, ear_r=-0.35, ear_l_yaw=-0.55, ear_r_yaw=0.55,
        tail=-1.05 - 0.16 * wave(p, 1, 0.35))


WALK = Gait(1.05, 0.98, 0.62, dict(bl=0.0, fl=0.25, br=0.5, fr=0.75), (0.125, 0.085), (0.95, 0.60), walk_body)
TROT = Gait(0.58, 1.62, 0.33, dict(fr=0.0, bl=0.0, fl=0.5, br=0.5), (0.215, 0.155), (1.35, 0.95), trot_body, snap=5, high=(0.40, 0.50))
GALLOP = Gait(0.50, 3.35, 0.165, dict(br=0.0, bl=0.11, fr=0.43, fl=0.56), (0.27, 0.23), (1.55, 1.15),
              gallop_body, reach=(0.0, 0.05), snap=6, high=(0.32, 0.62))


def neck_to(p, feet, x, y, head_pitch):
    """Posture `p` with its neck turned so the lips touch `(x, y)` with the head at `head_pitch`."""
    pose = solve(p, feet)
    base, chest_q = pose.world("neck_base")
    chest_pitch = p["pitch"] + p["spine"] + p["chest"]
    poll = sub((x, y, 0), qrot(turn(Z, head_pitch), LIPS))
    to = (poll[0] - base[0], poll[1] - base[1], 0)
    u, v = sub(REST["neck_mid"], REST["neck_base"]), sub(REST["head"], REST["neck_mid"])
    a, b = math.hypot(*u[:2]), math.hypot(*v[:2])
    d = math.hypot(*to)
    assert d < a + b, f"the lips are {d - a - b:.3f} m out of reach"
    top, low = two_bone(d, a, b)
    # The neck arches upward, as a lowered neck does.
    swing = math.atan2(to[1], to[0]) + top
    first = swing - math.atan2(u[1], u[0])
    second = swing - low - math.atan2(v[1], v[0])
    return {**p, "neck": first - chest_pitch, "mid": second - first, "head": head_pitch - second}


# Head down: the chest sinks between straight forelegs and the body tips onto them.
DOWN = posture(x=0.012, y=-0.006, pitch=-0.050, spine=-0.045, chest=-0.085, sink=0.050, brace=1.0)
FEED = neck_to(DOWN, stood(), 0.735, 0.012, -1.02)
SIP = neck_to(DOWN, stood(), 0.760, -0.004, -0.80)


def graze(t, seconds):
    u = math.tau * t / seconds
    # Crop, crop, crop with a short pull at each, sweeping slowly from side to side.
    pull = math.sin(9 * u) * (0.55 + 0.45 * math.sin(2 * u + 0.6))
    chew = 0.5 - 0.5 * math.cos(18 * u)
    q = dict(FEED)
    q["neck"] += 0.010 + 0.010 * pull
    q["head"] += -0.028 * pull
    q["neck_yaw"] = 0.075 * math.sin(u)
    q["mid_yaw"] = 0.085 * math.sin(u - 0.25)
    q["head_yaw"] = 0.05 * math.sin(u - 0.5)
    q["jaw"] = 0.10 * chew
    q["z"] = 0.004 * math.sin(u)
    q["ear_l"], q["ear_r"] = 0.12, 0.12
    q["ear_l_yaw"] = 0.45 * bump(t, 1.7, 0.16) - 0.3 * bump(t, 2.0, 0.16)
    q["ear_r_yaw"] = -0.45 * bump(t, 3.9, 0.16)
    q["tail_yaw"] = 0.5 * (bump(t, 2.9, 0.13) - bump(t, 3.12, 0.13) + bump(t, 3.34, 0.13) - 0.5 * bump(t, 3.56, 0.13))
    q["tail"] = -0.15 * bump(t, 3.2, 0.5)
    return solve(q, stood())


DRINK_DOWN, DRINK_UP = 1.5, 5.4


def drink(t, seconds):
    w = ease(t, 0.0, DRINK_DOWN) - ease(t, DRINK_UP, seconds - 0.1)
    # The neck leads the way down and up; the body follows.
    lead = ease(t, 0.0, DRINK_DOWN - 0.2) - ease(t, DRINK_UP, seconds - 0.3)
    q = mix(UP, SIP, w)
    for key in ("neck", "mid"):
        q[key] = lerp(UP[key], SIP[key], w)
    q["head"] = lerp(UP["head"], SIP["head"], lead)
    sipping = ease(t, DRINK_DOWN, DRINK_DOWN + 0.4) * (1 - ease(t, DRINK_UP - 0.5, DRINK_UP - 0.1))
    sip = 0.5 - 0.5 * math.cos(math.tau * 1.5 * (t - DRINK_DOWN))
    q["jaw"] = 0.085 * sipping * sip
    q["neck"] += 0.006 * sipping * math.sin(math.tau * 0.75 * (t - DRINK_DOWN))
    q["ear_l"], q["ear_r"] = 0.12 * w, 0.12 * w
    q["ear_l_yaw"] = 0.5 * bump(t, 2.8, 0.17)
    q["ear_r_yaw"] = -0.5 * (bump(t, 3.7, 0.17) + 0.6 * bump(t, 4.05, 0.17))
    q["tail_yaw"] = 0.45 * (bump(t, 4.4, 0.13) - bump(t, 4.62, 0.13) + 0.6 * bump(t, 4.84, 0.13))
    return solve(q, stood())


# Bedded: on the breastbone, forelegs folded back under the chest, hind legs folded forward beside
# the belly. Each entry is a fetlock's place, the pastern's pitch and the hoof's.
BED = posture(x=-0.03, y=-0.560, pitch=0.030, spine=-0.02, chest=0.0, roll=0.05, sink=-0.035,
              neck=-0.02, mid=0.04, head=-0.03, ear_l=0.05, ear_r=0.05)
FOLDED = dict(fl=((0.345, 0.050, -0.088), -1.80, -0.35), fr=((0.325, 0.052, 0.097), -1.80, -0.35),
              bl=((-0.030, 0.055, -0.165), 1.05, 0.10), br=((-0.075, 0.055, 0.160), 1.05, 0.10))
LIE_DOWN, GET_UP = 3.4, 2.9
# When each hoof leaves its standing place as the deer lies down, and when it swings back to it.
LIFTS = dict(fr=0.25, fl=0.62, br=1.25, bl=1.62)
SWINGS = dict(fl=1.20, fr=1.55, br=1.75, bl=2.10)
SWING_SECONDS = dict(f=0.55, b=0.42)


def foot(tag, x, y, z, pitch, hoof):
    """A hoof's path as five tracks."""
    tracks = [track(*k) for k in (x, y, z, pitch, hoof)]
    return lambda t: ((tracks[0](t), tracks[1](t), tracks[2](t)), tracks[3](t), tracks[4](t))


def lying_feet():
    paths = {}
    for tag in ("fr", "fl"):
        at = LIFTS[tag]
        # The knee goes down with the hoof folding back behind it, then slides out in front as the
        # chest settles onto the shin.
        x, y, z = standing(tag)
        (fx, fy, fz), pitch, hoof = FOLDED[tag]
        paths[tag] = foot(tag,
            [(at, x), (at + 0.75, 0.075), (1.75, 0.070), (LIE_DOWN - 0.35, fx)],
            [(at, y), (at + 0.38, 0.215), (at + 0.85, 0.062), (LIE_DOWN - 0.35, fy)],
            [(at, z), (LIE_DOWN - 0.35, fz)],
            [(at, 0), (at + 0.40, -1.05), (at + 0.85, -1.55), (LIE_DOWN - 0.35, pitch)],
            [(at, 0), (at + 0.45, -0.5), (LIE_DOWN - 0.35, hoof)])
    for tag in ("br", "bl"):
        at = LIFTS[tag]
        # One short step forward each, then the leg folds as the haunch goes down.
        x, y, z = standing(tag)
        (fx, fy, fz), pitch, hoof = FOLDED[tag]
        paths[tag] = foot(tag,
            [(at, x), (at + 0.40, x + 0.12), (LIE_DOWN - 0.35, fx)],
            [(at, y), (at + 0.20, y + 0.050), (at + 0.42, y + 0.004), (LIE_DOWN - 0.35, fy)],
            [(at, z), (LIE_DOWN - 0.45, fz)],
            [(at, 0), (at + 0.20, -0.25), (at + 0.42, 0.0), (LIE_DOWN - 0.35, pitch)],
            [(at, 0), (LIE_DOWN - 0.35, hoof)])
    return paths


LYING_FEET = lying_feet()
# Shoulder and hip heights drive the body: the fore end kneels first, then the haunches sink.
SHOULDER, HIP = 0.740, 0.800
BED_SHOULDER, BED_HIP = 0.208, 0.262


def ends(shoulder, hip, **rest):
    """A posture from the heights of the shoulder and hip joints, the back kept straight."""
    span = REST["leg_fl_upper"][0] - REST["leg_bl_hip"][0]
    level = SHOULDER - HIP
    pitch = math.asin((shoulder - hip - level) / span)
    lever = sub(REST["leg_bl_hip"], REST["pelvis"])
    y = hip - (REST["pelvis"][1] + math.sin(pitch) * lever[0] + math.cos(pitch) * lever[1])
    return posture(y=y, pitch=pitch, **rest)


def lie_down(t, _seconds):
    shoulder = track((0.1, SHOULDER - 0.004), (0.55, 0.690), (1.30, 0.400), (1.85, 0.375), (LIE_DOWN - 0.3, BED_SHOULDER))(t)
    hip = track((0.3, HIP - 0.004), (1.30, 0.735), (1.95, 0.600), (LIE_DOWN - 0.15, BED_HIP))(t)
    down = ease(t, 0.0, 1.2) * (1 - ease(t, 1.9, LIE_DOWN))
    done = ease(t, 1.2, LIE_DOWN)
    return solve(ends(
        shoulder, hip, x=lerp(-0.035 * ease(t, 0, 0.9), -0.03, done), roll=0.05 * done,
        z=0.014 * (bump(t, 0.55, 0.5) - bump(t, 1.05, 0.5)),
        neck=lerp(-0.02, -0.02, done) - 0.38 * down, mid=lerp(0.03, 0.04, done) + 0.02 * down,
        head=lerp(-0.02, -0.03, done) + 0.05 * down,
        splay=ease(t, 1.5, LIE_DOWN - 0.3), ear_l=0.05 * done, ear_r=0.05 * done, tail=0.12 * done),
        {tag: LYING_FEET[tag](t) for tag in TAGS})


def lying(t, seconds):
    u = math.tau * t / seconds
    breath = math.sin(2 * u)
    q = ends(BED_SHOULDER + 0.0015 * breath, BED_HIP + 0.002 * breath, x=-0.03, roll=0.05, splay=1.0,
             neck=-0.02 + 0.03 * math.sin(u), mid=0.04 - 0.02 * math.sin(u + 0.5),
             head=-0.03 + 0.02 * math.sin(u + 0.8), neck_yaw=0.05 * math.sin(u),
             mid_yaw=0.05 * math.sin(u - 0.3), head_yaw=0.06 * math.sin(u - 0.6), tail=0.12)
    chew = ease(t, 0.4, 0.8) * (1 - ease(t, 3.4, 3.8))
    q["jaw"] = 0.05 * chew * (0.5 - 0.5 * math.cos(math.tau * 1.5 * t))
    q["ear_l"], q["ear_r"] = 0.05, 0.05
    q["ear_l_yaw"] = 0.5 * bump(t, 1.4, 0.17)
    q["ear_r_yaw"] = -0.5 * (bump(t, 4.2, 0.17) + 0.7 * bump(t, 4.55, 0.17))
    return solve(q, FOLDED)


def rising_feet():
    paths = {}
    for tag in ("fl", "fr"):
        at = SWINGS[tag]
        # The shin slides back under the chest as the haunches lift, then the hoof swings out and lands.
        x, y, z = standing(tag)
        (fx, fy, fz), pitch, hoof = FOLDED[tag]
        paths[tag] = foot(tag,
            [(0.20, fx), (1.10, 0.075), (at, 0.075), (at + 0.52, x)],
            [(0.15, fy), (1.00, 0.062), (at, 0.066), (at + 0.27, 0.205), (at + 0.55, y)],
            [(0.15, fz), (at + 0.5, z)],
            [(0.15, pitch), (1.00, -1.55), (at, -1.50), (at + 0.30, -0.70), (at + 0.55, 0)],
            [(0.15, hoof), (at, -0.45), (at + 0.55, 0)])
    for tag in ("br", "bl"):
        at = SWINGS[tag]
        # The hind hooves find the ground under the belly and lift the haunches, then step back.
        x, y, z = standing(tag)
        (fx, fy, fz), pitch, hoof = FOLDED[tag]
        paths[tag] = foot(tag,
            [(0.05, fx), (0.55, -0.235), (at, -0.250), (at + 0.40, x)],
            [(0.05, fy), (0.55, y), (at, y), (at + 0.20, y + 0.050), (at + 0.42, y)],
            [(0.05, fz), (0.55, SIDE[tag] * 0.13), (at, SIDE[tag] * 0.13), (at + 0.40, z)],
            [(0.05, pitch), (0.55, 0.0), (at, 0.0), (at + 0.20, -0.25), (at + 0.42, 0)],
            [(0.05, hoof), (0.55, 0)])
    return paths


RISING_FEET = rising_feet()


def get_up(t, _seconds):
    hip = track((0.12, BED_HIP), (0.60, 0.420), (1.15, 0.690), (2.0, HIP - 0.020), (2.6, HIP - 0.004))(t)
    shoulder = track((0.08, BED_SHOULDER), (0.90, 0.395), (1.45, 0.415), (2.25, SHOULDER - 0.020), (2.7, SHOULDER - 0.004))(t)
    # The head swings down and forward to unload the haunches, then up.
    throw = ease(t, 0.0, 0.7) * (1 - ease(t, 1.1, 2.2))
    done = ease(t, 0.2, 2.2)
    return solve(ends(
        shoulder, hip, x=lerp(-0.03, 0.0, done) + 0.03 * throw, roll=0.05 * (1 - ease(t, 0.1, 0.9)), splay=1 - ease(t, 0.1, 1.3),
        neck=-0.02 - 0.42 * throw, mid=lerp(0.04, 0.03, done) + 0.04 * throw,
        head=lerp(-0.03, -0.02, done) + 0.12 * throw,
        ear_l=0.05 * (1 - done), ear_r=0.05 * (1 - done), tail=0.12 * (1 - done)),
        {tag: RISING_FEET[tag](t) for tag in TAGS})


RATE = 60
# name: (sampler, seconds, keys a second, whether it loops)
CLIPS = {
    "idle": (idle, 4.4, RATE, True),
    "walk": (WALK.at, WALK.seconds, 80, True),
    "trot": (TROT.at, TROT.seconds, 100, True),
    "gallop": (GALLOP.at, GALLOP.seconds, 120, True),
    "graze": (graze, 6.0, RATE, True),
    "drink": (drink, 7.2, RATE, False),
    "lie-down": (lie_down, LIE_DOWN, RATE, False),
    "lying": (lying, 5.6, RATE, True),
    "get-up": (get_up, GET_UP, RATE, False),
}
GAITS = dict(walk=WALK, trot=TROT, gallop=GALLOP)


def frames(name):
    sampler, seconds, rate, loop = CLIPS[name]
    n = round(seconds * rate)
    assert abs(n / rate - seconds) < 1e-9, name
    return [sampler(k / rate, seconds).frame() for k in range(n + (not loop))]


# The one authored contact: folding under the body, a hoof is lower than it stands and slides, which the
# cooker's height test reads as planted. Each hoof is down only while it stands in its own place.
CONTACTS = {
    "lie-down": {HOOVES[t]: [0.0, round(LIFTS[t] / LIE_DOWN, 6)] for t in TAGS},
    "get-up": {HOOVES[t]: [round((SWINGS[t] + SWING_SECONDS[t[0]]) / GET_UP, 6), 1.0] for t in TAGS},
}


def rig(clip):
    """The `.thloco` source: the default locomotion set, the legs, the bend, the look and the activities."""
    joints = lambda *rows: [dict(joint=j, share=s, limit=l) for j, s, l in rows]
    return dict(
        clips={name: clip(name) for name in CLIPS}, idle="idle", gaits=[dict(clip=name) for name in GAITS],
        feet=[dict(name=HOOVES[tag], chain=CHAINS[tag]) for tag in TAGS],
        bend=joints(("spine", 0.24, 0.20), ("chest", 0.18, 0.16), ("neck_base", 0.24, 0.26), ("neck_mid", 0.20, 0.24)),
        look=joints(("neck_base", 0.26, 0.45), ("neck_mid", 0.32, 0.50), ("head", 0.42, 0.60)),
        contacts=CONTACTS,
        activities=[dict(name="graze", clip="graze", play="loop"), dict(name="drink", clip="drink", play="once"),
                    dict(name="lie-down", clip="lie-down", play="once", then="lying"),
                    dict(name="get-up", clip="get-up", play="once")])
