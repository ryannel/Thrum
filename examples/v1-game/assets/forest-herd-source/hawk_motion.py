"""The hawk's skeleton and its five activities, as code: the editable master of its motion.

Every flight feather has a joint. A wing is three bones that fold like a Z in one plane, and the
feathers fan between them, so a wing opens and shuts by turning, never by shrinking.
"""
import math

from rig import Pose, Skeleton, X, Y, Z, add, bump, ease, lerp, qmul, qrot, smooth, sub, track, turn, unit

DEG = math.pi / 180
SIDES = dict(l=-1, r=1)
# In the plane of the open wing: angles from straight out, towards the tail.
ARM, FOREARM, HAND = (35.0, 0.122), (-31.6, 0.153), (13.0, 0.092)
SHOULDER = (0.085, 0.278, 0.045)
# Primaries from the wrist to the tip of the hand: angle and length.
PRIMARIES = [(72, .205), (66, .212), (60, .224), (53, .242), (46, .264), (39, .286), (32, .300), (25, .302),
             (18, .284), (11, .246)]
SECONDARIES = [(80 + 2.2 * i, .200 - .0012 * i) for i in range(10)]  # from the wrist to the elbow
TERTIALS = [(101, .182), (103, .165), (105, .145)]
TAIL = [(-1.5 - 5.2 * i, .222 - .0025 * i) for i in range(6)]  # each side, from the middle out


def out(angle, side, y=0.0):
    a = angle * DEG
    return (-math.sin(a), y, side * math.cos(a))


def build():
    joints = [
        ("root", None, (0.0, 0.0, 0.0)), ("body", "root", (0.0, 0.250, 0.0)),
        ("chest", "body", (0.055, 0.255, 0.0)), ("neck", "chest", (0.130, 0.272, 0.0)),
        ("head", "neck", (0.182, 0.297, 0.0)), ("beak", "head", (0.243, 0.293, 0.0)),
        ("tail", "body", (-0.140, 0.244, 0.0)),
    ]
    feathers = {}
    for tag, s in SIDES.items():
        joints += [(f"leg_{tag}_thigh", "body", (0.020, 0.205, s * 0.038)),
                   (f"leg_{tag}_tarsus", f"leg_{tag}_thigh", (-0.022, 0.108, s * 0.040)),
                   (f"leg_{tag}_foot", f"leg_{tag}_tarsus", (0.000, 0.020, s * 0.040)),
                   (f"leg_{tag}_toes", f"leg_{tag}_foot", (0.022, 0.014, s * 0.040))]
        shoulder = (SHOULDER[0], SHOULDER[1], s * SHOULDER[2])
        elbow = add(shoulder, tuple(ARM[1] * c for c in out(ARM[0], s, 0.03)))
        wrist = add(elbow, tuple(FOREARM[1] * c for c in out(FOREARM[0], s)))
        tip = add(wrist, tuple(HAND[1] * c for c in out(HAND[0], s)))
        joints += [(f"wing_{tag}_arm", "chest", shoulder), (f"wing_{tag}_forearm", f"wing_{tag}_arm", elbow),
                   (f"wing_{tag}_hand", f"wing_{tag}_forearm", wrist)]
        for name, bone, start, end, rows in (("primary", "hand", wrist, tip, PRIMARIES),
                                             ("secondary", "forearm", wrist, elbow, SECONDARIES),
                                             ("tertial", "arm", elbow, shoulder, TERTIALS)):
            for i, (a, length) in enumerate(rows):
                u = (i + 0.2) / len(rows) if name != "tertial" else 0.12 + 0.22 * i
                at = tuple(lerp(p, q, u) for p, q in zip(start, end))
                # Each feather lies a little under its inner neighbour.
                step = dict(primary=-0.0014 * i, secondary=0.0012 * (i + 1), tertial=0.0135 + 0.0014 * i)[name]
                at = (at[0] - 0.006, at[1] - 0.004 + step, at[2])
                joint = f"wing_{tag}_{name}_{i + 1}"
                joints.append((joint, f"wing_{tag}_{bone}", at))
                feathers[joint] = (name, i, s, at, out(a, s), length)
        for i, (a, length) in enumerate(TAIL):
            at = (-0.146 + 0.001 * i, 0.2455 - 0.0016 * i, s * (0.0035 + 0.0042 * i))
            joint = f"tail_{tag}_{i + 1}"
            joints.append((joint, "tail", at))
            feathers[joint] = ("tail", i, s, at, (-math.cos(a * DEG), 0.0, -s * math.sin(a * DEG)), length)
    return Skeleton(joints), feathers


SKELETON, FEATHERS = build()
REST = dict(zip(SKELETON.names, SKELETON.world))

POSTURE = dict(
    y=0.0, x=0.0, pitch=0.0, roll=0.0, chest=0.0, neck=0.0, head=0.0, head_yaw=0.0, head_roll=0.0, beak=0.0,
    tail=0.0, tail_yaw=0.0, fan=0.35,
    fold=0.0,  # 0 a wing at full stretch, 1 shut against the flank
    flap=0.0, elbow=0.0, wrist=0.0,  # degrees up at the shoulder, elbow and wrist
    sweep=0.0, twist=0.0,  # degrees forward, and leading edge up
    slot=0.0,  # the outer primaries' tips bend up and apart
    thigh=0.0, tarsus=0.0, foot=0.0, toes=0.0,  # degrees, in the model
    ruffle=0.0, stand=0.0,
)


def posture(**values):
    assert not set(values) - set(POSTURE), set(values) - set(POSTURE)
    return {**POSTURE, **values}


def mix(a, b, w, but=()):
    return {k: a[k] if k in but else lerp(a[k], b[k], w) for k in a}


def wing(pose, p, tag, side):
    chest, chest_q = pose.world("chest")
    f = max(0.0, min(1.0, p["fold"]))
    # Shut, the wing's plane turns from level to lie down the flank, closing towards the tail.
    shut = smooth((f - 0.25) / 0.75)
    level = lerp(p["flap"], -60.0, shut)
    base = qmul(chest_q, qmul(turn(Y, -side * (-p["sweep"] * (1 - shut) + 14.5 * shut) * DEG),
                              qmul(turn(Z, (p["twist"] * (1 - shut) - 1.0 * shut) * DEG), turn(X, -side * level * DEG))))
    pose.set(f"wing_{tag}_arm", shift=(-0.006 * shut, 0.016 * shut, side * 0.012 * shut))
    bones = {}
    lift = 0.0
    for bone, open_, closed, up in (("arm", ARM[0], 84.0, 0.0), ("forearm", FOREARM[0], -83.0, p["elbow"]),
                                    ("hand", HAND[0], 86.0, p["wrist"])):
        lift += up * (1 - shut)
        plane = qmul(base, turn(X, -side * lift * DEG))
        bones[bone] = plane
        pose.aim(f"wing_{tag}_{bone}", qmul(plane, turn(Y, -side * (lerp(open_, closed, f) - open_) * DEG)))
    for name, bone, rows, closed in (("primary", "hand", PRIMARIES, lambda i: 90.0 - 0.45 * i),
                                     ("secondary", "forearm", SECONDARIES, lambda i: 93.0 - 0.9 * i),
                                     ("tertial", "arm", TERTIALS, lambda i: 90.0 - 1.5 * i)):
        for i, (open_, _) in enumerate(rows):
            # The fan closes a little ahead of the bones, so it never gapes.
            a = lerp(open_, closed(i), smooth(f * 1.1))
            bend = p["slot"] * (1 - shut) * max(0, i - 3) / 6 if name == "primary" else 0.0
            q = qmul(bones[bone], qmul(turn(X, -side * bend * DEG), turn(Y, -side * (a - open_) * DEG)))
            pose.aim(f"wing_{tag}_{name}_{i + 1}", q)


def leg(pose, p, tag):
    pose.aim(f"leg_{tag}_thigh", turn(Z, p["thigh"] * DEG))
    pose.aim(f"leg_{tag}_tarsus", turn(Z, p["tarsus"] * DEG))
    pose.aim(f"leg_{tag}_foot", turn(Z, p["foot"] * DEG))
    pose.set(f"leg_{tag}_toes", turn(Z, -p["toes"] * DEG))


def solve(p):
    pose = Pose(SKELETON)
    body = SKELETON.index["body"]
    pose.set("body", qmul(turn(Z, p["pitch"] * DEG), turn(X, p["roll"] * DEG)), (p["x"], p["y"], 0))
    pose.set("chest", turn(Z, p["chest"] * DEG))
    for tag in SIDES:
        leg(pose, p, tag)
    if p["stand"] > 0:
        # Standing, the body rides wherever its bent legs carry it over still feet.
        a, b = pose.world("leg_l_foot")[0], pose.world("leg_r_foot")[0]
        off = ((a[0] + b[0]) / 2 - REST["leg_l_foot"][0], (a[1] + b[1]) / 2 - REST["leg_l_foot"][1], 0)
        pose.t[body] = sub(pose.t[body], tuple(p["stand"] * c for c in off))
    pose.set("neck", turn(Z, p["neck"] * DEG))
    pose.set("head", qmul(qmul(turn(Y, p["head_yaw"] * DEG), turn(Z, p["head"] * DEG)), turn(X, p["head_roll"] * DEG)))
    pose.set("beak", turn(Z, -p["beak"] * DEG))
    pose.set("tail", qmul(turn(Y, p["tail_yaw"] * DEG), turn(Z, p["tail"] * DEG)))
    for tag, side in SIDES.items():
        wing(pose, p, tag, side)
        for i in range(6):
            spread = lerp(-3.6, 7.0, p["fan"]) * (i + 0.3)
            pose.set(f"tail_{tag}_{i + 1}", turn(Y, side * spread * DEG))
    return pose


TUCKED = dict(thigh=-62.0, tarsus=-96.0, foot=-118.0, toes=48.0)

PERCH = posture(pitch=50.0, chest=4.0, neck=-16.0, head=-34.0, tail=-7.0, fan=0.0, fold=1.0,
                thigh=18.0, tarsus=-8.0, foot=0.0, toes=14.0, stand=1.0)


def saccade(t, *turns):
    """Quick head turns that hold between them, as a hawk looks about."""
    v = turns[0][1]
    for (_, a), (at, b) in zip(turns, turns[1:]):
        v = lerp(v, b, smooth((t - at) / 0.13))
    return v


def perched(t, seconds):
    u = math.tau * t / seconds
    breath = math.sin(3 * u)
    p = dict(PERCH)
    p["pitch"] += 0.5 * breath + 0.8 * math.sin(u)
    p["chest"] += 0.7 * breath
    p["head_yaw"] = saccade(t, (0, 8), (0.9, 34), (2.1, 12), (2.9, -30), (4.4, -44), (5.3, -6), (6.0, 8))
    p["head_roll"] = saccade(t, (0, 0), (2.1, 7), (2.9, 0), (4.4, -6), (5.3, 0))
    p["neck"] -= 0.5 * breath
    p["head"] -= 0.8 * math.sin(u) - saccade(t, (0, 0), (2.1, -5), (2.9, 0))
    p["tail"] += 5.0 * bump(t, 3.7, 0.22) - 2.5 * bump(t, 4.0, 0.22)
    p["fan"] = 0.12 * bump(t, 3.8, 0.4)
    return solve(p)


def beat(phase, power=1.0):
    """A wingbeat from the top: the wing sweeps down at full stretch, folds at the wrist and comes up."""
    down = 0.54
    phase %= 1.0
    if phase < down:
        u = phase / down
        arc = math.cos(math.pi * u)
    else:
        u = (phase - down) / (1 - down)
        arc = -math.cos(math.pi * u)
    rising = math.sin(math.pi * (phase - down) / (1 - down)) ** 2 if phase >= down else 0.0
    falling = math.sin(math.pi * phase / down) ** 2 if phase < down else 0.0
    lag = math.cos(math.tau * (phase - 0.09))
    return dict(
        flap=12.0 + 43.0 * power * arc, elbow=-6.0 + 7.0 * lag - 5.0 * rising, wrist=-3.0 + 15.0 * falling - 22.0 * rising,
        sweep=9.0 * falling * power - 8.0 * rising, twist=-9.0 * falling + 13.0 * rising,
        fold=0.05 + 0.36 * rising * power, slot=20.0 * falling + 2.0)


def flapping(phase):
    return posture(y=-0.016 * math.cos(math.tau * (phase - 0.06)), pitch=7.0 + 2.5 * math.sin(math.tau * phase), chest=1.0,
                   neck=-3.0, head=-5.0 - 2.5 * math.sin(math.tau * phase), tail=-3.0 - 4.0 * math.sin(math.tau * phase),
                   fan=0.30 + 0.14 * math.sin(math.tau * phase), **beat(phase), **TUCKED)


def flap(t, seconds):
    return solve(flapping(t / seconds))


def gliding(t, seconds):
    u = math.tau * t / seconds
    trim = math.sin(2 * u)
    return posture(y=0.004 * math.sin(u), pitch=2.0 + 0.8 * math.sin(u), roll=2.4 * math.sin(u), neck=-1.0,
                   head=-3.0 - 0.8 * math.sin(u), head_yaw=saccade(t, (0, 0), (0.8, 16), (2.0, -4), (2.9, -18), (3.8, 0)),
                   tail=-2.0 + 1.5 * trim, tail_yaw=2.5 * math.sin(u - 0.5), fan=0.80 + 0.08 * trim, fold=0.045 + 0.02 * trim,
                   flap=7.5 + 1.2 * trim, elbow=-1.5, wrist=2.5 + 1.0 * trim, sweep=3.0, twist=1.0 * trim, slot=17.0 + 2.0 * trim, **TUCKED)


def glide(t, seconds):
    return solve(gliding(t, seconds))


BEAT = 0.40
PUSH = 0.42  # the feet leave the perch
TAKE_OFF = PUSH + 0.04 + 2 * BEAT


def take_off(t, _seconds):
    # Lean and crouch as the wings come open and up, spring, then beat hard away.
    crouch = track((0, 0), (0.25, 1), (0.34, 0.85), (PUSH, 0))(t)
    lean = ease(t, 0.0, PUSH)
    away = ease(t, PUSH, PUSH + 0.34)
    opening = ease(t, 0.06, 0.40)
    phase = (t - PUSH - 0.04) / BEAT
    ready = {**beat(0.0, 1.12), "slot": 6.0}
    wings = ready if phase < 0 else beat(phase, lerp(1.30, 1.0, smooth(phase / 2)))
    p = posture(
        pitch=lerp(lerp(50.0, 34.0, lean), 7.0, ease(t, PUSH, PUSH + 0.75)), chest=lerp(4.0, 1.0, away),
        neck=lerp(-16.0, -3.0, away) - 4 * crouch, head=lerp(lerp(-34.0, -20.0, lean), -5.0, away) + 5 * crouch,
        tail=lerp(-7.0, -3.0, away) + 12 * crouch * lean - 9 * bump(t, PUSH + 0.12, 0.2), fan=lerp(0.0, 0.75, opening) - 0.45 * ease(t, PUSH + 0.3, TAKE_OFF),
        thigh=lerp(18.0 + 34.0 * crouch - 26.0 * lean * (1 - crouch), TUCKED["thigh"], away),
        tarsus=lerp(-8.0 - 34.0 * crouch - 6.0 * lean * (1 - crouch), TUCKED["tarsus"], away),
        foot=lerp(-30.0 * ease(t, PUSH - 0.05, PUSH + 0.06), TUCKED["foot"], away), toes=lerp(14.0, TUCKED["toes"], away),
        stand=1.0 - ease(t, PUSH, PUSH + 0.30), y=-0.016 * math.cos(math.tau * (phase - 0.06)) * away, **wings)
    p["fold"] = lerp(1.0, p["fold"], opening)
    if t > TAKE_OFF - 0.25:
        p = mix(p, flapping(phase % 1.0), ease(t, TAKE_OFF - 0.25, TAKE_OFF))
    return solve(p)


TOUCH = 0.80  # the feet meet the perch
LAND = 1.90


def land(t, seconds):
    # Flare: the body swings up behind reaching feet and the wings brake in short beats. Then the legs
    # take the weight and the wings shut.
    flare = ease(t, 0.0, 0.52)
    reach = ease(t, 0.12, 0.62)
    sink = track((TOUCH - 0.02, 0), (TOUCH + 0.14, 1), (TOUCH + 0.55, 0))(t)
    down = ease(t, TOUCH - 0.02, TOUCH + 0.50)
    glide_ = gliding(0.0, 4.0)
    phase = (t - 0.18) / 0.31
    beating = ease(t, 0.14, 0.30) * (1 - ease(t, TOUCH - 0.02, TOUCH + 0.16))
    b = beat(phase + 0.95, 0.72)
    high = dict(flap=24.0, elbow=2.0, wrist=6.0, sweep=17.0, twist=20.0, fold=0.08, slot=20.0)
    b["sweep"] += 15.0
    b["twist"] += 16.0
    wings = {k: lerp(glide_[k], lerp(high[k], b[k], beating), flare) for k in high}
    wings["fold"] = lerp(wings["fold"], 1.0, ease(t, TOUCH + 0.08, LAND - 0.15))
    p = posture(
        pitch=lerp(lerp(2.0, 58.0, flare), 50.0, down) - 13.0 * sink, chest=4.0 * flare,
        neck=lerp(-1.0, -16.0, flare), head=lerp(-3.0, -36.0, flare) + 2.0 * down + 9.0 * sink,
        tail=lerp(-2.0, -24.0, flare * (1 - down)) - 7.0 * down + 8.0 * sink, fan=lerp(0.8, 1.0, flare) * (1 - ease(t, TOUCH + 0.1, TOUCH + 0.6)),
        thigh=lerp(TUCKED["thigh"], lerp(48.0, 18.0, down), reach) + 26.0 * sink,
        tarsus=lerp(TUCKED["tarsus"], lerp(18.0, -8.0, down), reach) - 26.0 * sink,
        foot=lerp(TUCKED["foot"], 26.0 * (1 - ease(t, TOUCH - 0.12, TOUCH)), reach),
        toes=lerp(TUCKED["toes"], lerp(-14.0, 14.0, ease(t, TOUCH - 0.02, TOUCH + 0.10)), reach),
        stand=ease(t, 0.10, TOUCH - 0.06), **wings)
    p = mix(p, {**PERCH, "head_yaw": 8.0}, ease(t, LAND - 0.45, LAND))
    return solve(p)


CLIPS = {
    "perched": (perched, 6.6, 60, True),
    "take-off": (take_off, TAKE_OFF, 100, False),
    "flap": (flap, BEAT, 120, True),
    "glide": (glide, 4.0, 60, True),
    "land": (land, LAND, 100, False),
}


def frames(name):
    sampler, seconds, rate, loop = CLIPS[name]
    n = round(seconds * rate)
    assert abs(n / rate - seconds) < 1e-9, name
    return [sampler(k / rate, seconds).frame() for k in range(n + (not loop))]


def rig(clip):
    """The `.thloco` source. A hawk stands on nothing the ground layer plants, so it names no foot."""
    return dict(
        clips={name: clip(name) for name in CLIPS}, feet=[],
        activities=[dict(name="perched", clip="perched", play="loop"),
                    dict(name="take-off", clip="take-off", play="once", then="flap"),
                    dict(name="flap", clip="flap", play="loop"), dict(name="glide", clip="glide", play="loop"),
                    dict(name="land", clip="land", play="once", then="perched")])
