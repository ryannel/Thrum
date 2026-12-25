#!/usr/bin/env python3
"""Write person.glb: a small traveller in a cloak who walks, runs, crouches, climbs and waves.

Change a number and run `python3 assets/person.py`. A running game shows the new walk.
It needs Python 3 and nothing else. The person faces +z, as glTF says, with +x to the left.
"""

import json
import math
import struct
from dataclasses import dataclass
from pathlib import Path


@dataclass
class Gait:
    """A way of going. Angles are in degrees, lengths in metres."""

    seconds: float  # for two steps
    stride: float  # the way gone in that time
    on_ground: float  # the share of it that each foot is on the ground
    lift: float  # how high the ankle swings through
    lean: float  # of the chest, forward
    arm_swing: float
    elbow: float = 14  # how far the elbow is bent
    bounce: float = 0.022  # how far the hips rise and fall
    toe_off: float = 48  # how far the heel tips up as the foot leaves
    heel: float = 16  # how far the toes are up as it lands
    low: float = 0  # how far the hips are down on bent knees


WALK = Gait(seconds=1.02, stride=1.45, on_ground=0.62, lift=0.10, lean=3, arm_swing=24, bounce=0.035)
RUN = Gait(seconds=0.62, stride=3.1, on_ground=0.34, lift=0.30, lean=11, arm_swing=44,
           elbow=82, bounce=0.045, toe_off=52, heel=6)
CROUCH = Gait(seconds=1.05, stride=1.05, on_ground=0.62, lift=0.11, lean=17, arm_swing=12,
              elbow=34, bounce=0.02, toe_off=40, heel=8, low=0.23)
IDLE_SECONDS = 4.0
KEYS_A_SECOND = 30

# The bones: what each hangs from, and where it is below that. They all rest unturned.
THIGH, SHIN, ANKLE = 0.42, 0.41, 0.085
BONES = {
    "hips": (None, (0, 0.925, 0)),
    "spine": ("hips", (0, 0.11, -0.005)),
    "chest": ("spine", (0, 0.17, 0)),
    "neck": ("chest", (0, 0.235, -0.005)),
    "head": ("neck", (0, 0.085, 0.015)),
}
for side, sign in (("l", 1), ("r", -1)):
    BONES[f"upperarm_{side}"] = ("chest", (sign * 0.175, 0.155, -0.005))
    BONES[f"forearm_{side}"] = (f"upperarm_{side}", (0, -0.255, 0))
    BONES[f"hand_{side}"] = (f"forearm_{side}", (0, -0.235, 0))
    BONES[f"thigh_{side}"] = ("hips", (sign * 0.09, -0.01, 0))
    BONES[f"shin_{side}"] = (f"thigh_{side}", (0, -THIGH, 0))
    BONES[f"foot_{side}"] = (f"shin_{side}", (0, -SHIN, 0))
    BONES[f"toe_{side}"] = (f"foot_{side}", (0, 0.03 - ANKLE, 0.125))
NAMES = list(BONES)
# From the ankle to the points a foot rolls over, back and forward, at the ground.
HEEL, BALL = -0.055, 0.125

COLORS = {
    "coat": (0xF3, 0xE3, 0xC3),
    "trim": (0xE2, 0x69, 0x4A),
    "trousers": (0x3A, 0x4F, 0x5C),
    "boots": (0x6B, 0x45, 0x33),
    "skin": (0xD9, 0x9A, 0x72),
    "hair": (0x4A, 0x2C, 0x22),
    "eyes": (0x22, 0x1A, 0x1A),
    "cloak": (0x2F, 0x63, 0x66),
}


# Vectors are tuples of three, and turns are quaternions of x, y, z and w.
def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def scale(a, by):
    return tuple(x * by for x in a)


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(a):
    length = math.sqrt(sum(x * x for x in a)) or 1.0
    return scale(a, 1 / length)


def turn(axis, degrees):
    half = math.radians(degrees) / 2
    return (*scale(axis, math.sin(half)), math.cos(half))


def times(a, b):
    """The turn b, and then the turn a."""
    v = add(add(scale(b[:3], a[3]), scale(a[:3], b[3])), cross(a[:3], b[:3]))
    return (*v, a[3] * b[3] - sum(x * y for x, y in zip(a[:3], b[:3])))


def back(q):
    return (-q[0], -q[1], -q[2], q[3])


def rotate(q, v):
    twice = scale(cross(q[:3], v), 2)
    return add(add(v, scale(twice, q[3])), cross(q[:3], twice))


X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)
STILL = (0.0, 0.0, 0.0, 1.0)


def smooth(at):
    at = min(max(at, 0.0), 1.0)
    return at * at * (3 - 2 * at)


def wave(at):
    return math.sin(math.tau * at)


# ------------------------------------------------------------------------------------------ poses
STOOD = 0.9215  # how high the hips are over straight legs


def pose_of(turns, hips):
    """Turns in the model's space become turns under each bone's parent."""
    local = {}
    for name, (parent, _) in BONES.items():
        whole = turns.setdefault(name, turns[parent] if parent else STILL)
        local[name] = times(back(turns[parent]), whole) if parent else whole
    return hips, local


def bend_leg(turns, hips, side, ankle, foot, toe, out):
    """Bend a leg so that its ankle is at `ankle`, with its knee forward."""
    top = add(hips, rotate(turns["hips"], BONES[f"thigh_{side}"][1]))
    # The knee's hinge lies across the leg, turned out as far as the foot is.
    ahead = rotate(turn(Y, out), Z)
    bend_two(turns, (f"thigh_{side}", f"shin_{side}"), (THIGH, SHIN), top, ankle, ahead)
    turns[f"foot_{side}"] = times(turn(Y, out), turn(X, foot))
    turns[f"toe_{side}"] = times(turn(Y, out), turn(X, toe))


def bend_two(turns, bones, lengths, top, end, toward):
    """Turn two bones of these lengths so that they reach from `top` to `end`, bent `toward`."""
    upper, lower = lengths
    down = sub(end, top)
    reach = min(math.sqrt(sum(x * x for x in down)), 0.998 * (upper + lower))
    along = unit(down)
    hinge = unit(cross(along, toward))
    first = math.acos((upper**2 + reach**2 - lower**2) / (2 * upper * reach))
    second = math.acos((lower**2 + reach**2 - upper**2) / (2 * lower * reach))
    for bone, way in zip(bones, (first, -second)):
        turns[bone] = frame(hinge, rotate(turn(hinge, math.degrees(way)), along))


def frame(hinge, down):
    """The turn that takes -y to `down` and x to `hinge`, turned the short way."""
    x, y = scale(hinge, -1), scale(down, -1)
    z = cross(x, y)
    # The largest part of the turn is found first, and the others from it.
    a, b, c = zip(x, y, z)
    trace = (a[0], b[1], c[2])
    whole = [math.sqrt(max(0.0, 1 + 2 * part - sum(trace))) / 2 for part in trace]
    whole.append(math.sqrt(max(0.0, 1 + sum(trace))) / 2)
    pairs = {(0, 1): b[0] + a[1], (0, 2): c[0] + a[2], (1, 2): c[1] + b[2],
             (0, 3): c[1] - b[2], (1, 3): a[2] - c[0], (2, 3): b[0] - a[1]}
    most = max(range(4), key=lambda part: whole[part])
    return tuple(whole[most] if part == most else
                 pairs[min(part, most), max(part, most)] / (4 * whole[most]) for part in range(4))


def foot_at(gait, at):
    """The ankle ahead of the hips and over the ground, and the pitch of the foot and the toes."""
    went = gait.stride * at
    on = gait.on_ground
    # The foot stands on one spot, which the body passes over: the heel first, then the ball.
    ball_first = gait.stride * on / 2 + 0.055
    if at < on:
        landed, leaves = smooth(at / (0.16 * on)), smooth((at / on - 0.55) / 0.45)
        pitch = -gait.heel * (1 - landed) + gait.toe_off * leaves
        pivot = BALL if pitch > 0 else HEEL
        spot = ball_first - BALL + pivot - went
        rolled = rotate(turn(X, pitch), (0, ANKLE, -pivot))
        return spot + rolled[2], rolled[1], pitch, max(0.0, pitch) * 0.08
    # Through the air, from how it left to how it lands.
    swing = (at - on) / (1 - on)
    z0, y0, pitch0, _ = foot_at(gait, on - 1e-6)
    z1, y1, pitch1, _ = foot_at(gait, 0.0)
    slope = -gait.stride * (1 - on)
    t, t2, t3 = swing, swing**2, swing**3
    z = ((2 * t3 - 3 * t2 + 1) * z0 + (t3 - 2 * t2 + t) * slope
         + (3 * t2 - 2 * t3) * z1 + (t3 - t2) * slope)
    early = math.sin(math.pi * swing**0.8)
    y = y0 + (y1 - y0) * smooth(swing) + gait.lift * early**2 * (1 - 0.35 * swing)
    pitch = pitch0 + (pitch1 - pitch0) * smooth(swing * 1.15)
    return z, y, pitch, 0.0


def going(gait, at):
    """A gait's pose at a share of its cycle, which starts as the left foot lands."""
    feet = {"l": foot_at(gait, at % 1), "r": foot_at(gait, (at + 0.5) % 1)}
    sway = wave(at - gait.on_ground / 2 + 0.25)
    # A walk is highest over the standing leg, and a run in the air.
    runs = gait.on_ground < 0.5
    middle = at - gait.on_ground / 2
    rise = gait.bounce * math.cos(2 * math.tau * middle) * (-1 if runs else 1)
    hips = [sway * (0.012 if runs else 0.022), hip_height(gait) + rise - gait.low, 0.0]
    yaw = wave(at + 0.25)  # The left hip is ahead as the left foot lands.
    turns = {"hips": times(turn(Y, -7 * yaw), times(turn(X, gait.lean * 0.55), turn(Z, -3 * sway)))}
    turns["spine"] = times(turn(Y, 1 * yaw), turn(X, gait.lean * 0.8))
    turns["chest"] = times(turn(Y, 9 * yaw), times(turn(X, gait.lean), turn(Z, 1.5 * sway)))
    turns["neck"] = times(turn(Y, 4 * yaw), turn(X, gait.lean * 0.5))
    turns["head"] = turn(X, gait.lean * 0.15 + (1.5 if runs else 0) * wave(2 * middle))
    for side, sign in (("l", 1), ("r", -1)):
        z, y, pitch, toe = feet[side]
        ankle = (sign * (0.055 if runs else 0.07) + hips[0] * 0.2, y, z)
        bend_leg(turns, hips, side, ankle, pitch, toe, sign * 4)
        # Each arm goes with the other leg.
        swing = -sign * wave(at + 0.25)
        lifted = -gait.arm_swing * swing + (8 if runs else -2)
        upper = times(turn(Z, sign * (10 if runs else 7)), turn(X, lifted))
        upper = times(turn(Y, 9 * yaw), upper)
        turns[f"upperarm_{side}"] = upper
        bend = gait.elbow * (1 + (0.22 if runs else 0.8) * swing)
        inward = turn(Y, -sign * (26 if runs else 8))
        turns[f"forearm_{side}"] = times(upper, times(inward, turn(X, -bend)))
        turns[f"hand_{side}"] = times(turns[f"forearm_{side}"], turn(X, -8))
    return pose_of(turns, tuple(hips))


def hip_height(gait):
    """As high as a standing person's, or as high as lets both legs reach the ground."""
    most = BONES["hips"][1][1] - gait.bounce
    runs = gait.on_ground < 0.5
    for step in range(100):
        at = step / 100
        z, y, _, _ = foot_at(gait, at)
        rise = gait.bounce * math.cos(2 * math.tau * (at - gait.on_ground / 2))
        reach = 0.985 * (THIGH + SHIN)
        if at < gait.on_ground and abs(z) < reach:
            most = min(most, y + math.sqrt(reach**2 - z**2) + 0.01 - (-rise if runs else rise))
    return most


def idling(at):
    """Breath, and the weight going from one leg to the other. The feet stay where they are."""
    breath, shift = wave(2 * at), wave(at)
    hips = (0.012 * shift, 0.9215 + 0.0015 * breath, -0.004)
    turns = {
        "hips": times(turn(Y, 2 * shift), turn(Z, -1.6 * shift)),
        "spine": turn(Z, 0.4 * shift),
        "chest": times(turn(Y, -1.5 * shift), turn(X, 2 - 1.2 * breath)),
        "neck": turn(X, 3),
        "head": times(turn(Y, 5 * wave(at - 0.1)), turn(X, 0.8 * breath)),
    }
    for side, sign in (("l", 1), ("r", -1)):
        bend_leg(turns, hips, side, (sign * 0.095, ANKLE, 0.0), 0, 0, sign * 9)
        upper = times(turn(Z, sign * (8 + 0.6 * breath)), turn(X, 3 + sign * 1.5 * shift))
        turns[f"upperarm_{side}"] = upper
        turns[f"forearm_{side}"] = times(upper, times(turn(Y, -sign * 18), turn(X, -17 - breath)))
        turns[f"hand_{side}"] = times(turns[f"forearm_{side}"], turn(X, -6))
    return pose_of(turns, hips)


def between(poses, at):
    """The numbers of a few poses, eased from each to the next. Each pose has its time first."""
    for (start, *a), (end, *b) in zip(poses, poses[1:]):
        if at <= end:
            share = smooth((at - start) / (end - start))
            return [x + (y - x) * share for x, y in zip(a, b)]
    return list(poses[-1][1:])


def in_the_air(hips, lean, knees, arms):
    """A pose off the ground: how high the hips are, how far the trunk leans, how far each knee is
    drawn up and ahead, and how far the arms are lifted to the side and bent."""
    hips = (0, hips, 0)
    turns = {"hips": turn(X, lean * 0.5), "spine": turn(X, lean * 0.8), "chest": turn(X, lean),
             "neck": turn(X, lean * 0.4), "head": turn(X, -lean * 0.2)}
    leg = THIGH + SHIN
    for (side, sign), (drawn, ahead) in zip((("l", 1), ("r", -1)), knees):
        ankle = (sign * 0.10, hips[1] - 0.02 - leg * (1 - drawn), ahead)
        bend_leg(turns, hips, side, ankle, 28 * min(1, drawn * 5), 0, sign * 7)
        out, forward, bent = arms
        upper = times(turn(Z, sign * out), turn(X, -forward))
        turns[f"upperarm_{side}"] = upper
        turns[f"forearm_{side}"] = times(upper, times(turn(Y, -sign * 30), turn(X, -bent)))
        turns[f"hand_{side}"] = times(turns[f"forearm_{side}"], turn(X, -5))
    return pose_of(turns, hips)


# What a person does with the hands while the legs walk, and crouching: moments with their time
# first. A moment changes what it names, and what it leaves out goes on from the one before.
REST = {
    "low": 0.0,  # how far the hips are down
    "lean": 2.0, "twist": 0.0,  # of the chest, forward and to the left
    "nod": 3.0, "look": 0.0,  # of the head, down and to the left
    # Each hand from its shoulder: out to its side, up, and ahead.
    "left": (0.05, -0.465, 0.05), "right": (0.05, -0.465, 0.05),
    # Which way each elbow points, in the same, and how the hand is turned: up at the wrist, and
    # its thumb inward.
    "left_elbow": (0.4, -0.5, -1.0), "right_elbow": (0.4, -0.5, -1.0),
    "left_hand": (0.0, 0.0), "right_hand": (0.0, 0.0),
}
# The right hand carries, so the left one waves.
WAVE = [(0.0, {}),
        (0.22, {"left": (0.22, 0.24, 0.14), "left_elbow": (1, -0.6, -0.3), "left_hand": (0, 90),
                "lean": 0, "nod": -2, "look": 5}),
        (0.36, {"left": (0.32, 0.20, 0.13)}), (0.50, {"left": (0.13, 0.26, 0.14)}),
        (0.64, {"left": (0.32, 0.20, 0.13)}), (0.78, {"left": (0.16, 0.25, 0.14)}),
        (1.0, REST)]
# Something is held up before the shoulder, as a torch is.
HELD = {"right": (0.08, -0.15, 0.33), "right_elbow": (0.35, -1, -0.5), "right_hand": (-28, 0)}
CARRY = [(0.0, HELD)]
# A hand goes out to a table and brings what stands there to where it carries it.
TAKE = [(0.0, {}),
        (0.45, {"right": (-0.02, -0.27, 0.38), "right_hand": (24, 0), "lean": 20, "twist": 12, "nod": 22}),
        (0.55, {}), (1.0, {**REST, **HELD})]
CROUCHED = [(0.0, {"low": 0.23, "lean": 24, "nod": -14, "left": (0.06, -0.33, 0.24),
                   "right": (0.06, -0.33, 0.24)})]


def moment(moments, at):
    """What is asked at a share of the time, eased from each moment to the next."""
    now = dict(REST)
    earlier = 0.0, now
    for time, changed in moments:
        now = {**earlier[1], **changed}
        if at <= time:
            share = smooth((at - earlier[0]) / (time - earlier[0])) if time else 1
            return {name: ease(earlier[1][name], now[name], share) for name in now}
        earlier = time, now
    return now


def ease(a, b, share):
    if isinstance(a, tuple):
        return tuple(ease(x, y, share) for x, y in zip(a, b))
    return a + (b - a) * share


def doing(moments, breath=0.0):
    """Both feet stand, and the rest does what the moments say."""
    def pose(at):
        now, air = moment(moments, at), breath * wave(2 * at)
        lean, twist = now["lean"] + air, now["twist"]
        hips = (0.0, STOOD - now["low"] + 0.0015 * air, -0.25 * now["low"])
        chest = times(turn(Y, twist), turn(X, lean))
        turns = {"hips": turn(X, lean * 0.3), "spine": times(turn(Y, twist * 0.4), turn(X, lean * 0.7)),
                 "chest": chest, "neck": times(turn(Y, now["look"] * 0.5), turn(X, now["nod"] * 0.5)),
                 "head": times(turn(Y, now["look"]), turn(X, now["nod"]))}
        for side, sign in (("l", 1), ("r", -1)):
            ankle = (sign * (0.095 + 0.12 * now["low"]), ANKLE, sign * 0.55 * now["low"])
            bend_leg(turns, hips, side, ankle, 0, 0, sign * 9)
        arms_to(turns, now)
        return pose_of(turns, hips)
    return pose


def arms_to(turns, now):
    """Both hands where a moment has them, from the shoulders and with the chest."""
    for side, sign, name in (("l", 1, "left"), ("r", -1, "right")):
        upper, fore = f"upperarm_{side}", f"forearm_{side}"
        lengths = (-BONES[fore][1][1], -BONES[f"hand_{side}"][1][1])
        # A longer arm reaches further.
        far = sum(lengths) / 0.49
        out, up, ahead = (far * part for part in now[name])
        elbow = tuple(way * part for way, part in zip((sign, 1, 1), now[f"{name}_elbow"]))
        bend_two(turns, (upper, fore), lengths, (0, 0, 0), (sign * out, up, ahead), elbow)
        for bone in (upper, fore):
            # A knee is ahead of its leg, and an elbow behind its arm.
            turns[bone] = times(turns["chest"], times(turns[bone], turn(Y, 180)))
        bent, thumb = now[f"{name}_hand"]
        palm = times(palm_of(turns[fore], turns["chest"], sign), turn(Y, -sign * thumb))
        # The forearm turns half of the way with the hand, or its skin would be wrung at the wrist.
        x, y, z, w = times(back(turns[fore]), palm)
        rolls = math.degrees(2 * math.atan2(y, w))
        rolls = (rolls + 180) % 360 - 180
        turns[fore] = times(turns[fore], turn(Y, rolls / 2))
        turns[f"hand_{side}"] = times(palm, turn(X, -bent))


def palm_of(fore, chest, sign):
    """A hand in line with its forearm, whose thumb is up or ahead."""
    down = rotate(fore, (0, -1, 0))
    ahead = rotate(chest, unit((0, 1.0, 0.35)))
    thumb = sub(ahead, scale(down, sum(a * b for a, b in zip(ahead, down))))
    thumb = unit(thumb)
    return frame(cross(down, thumb), down)


# Poses in time: lean, how far the left knee is drawn up and ahead, the same of the right, and the
# arms. The game leaves the ground at the first, and a figure falls once it no longer rises.
LEAP = [(0, 8, 0.01, -0.10, 0.02, -0.02, 14, -20, 20), (0.35, 3, 0.05, -0.02, 0.20, 0.17, 38, 40, 55),
        (1, 5, 0.10, 0.00, 0.22, 0.16, 46, 34, 48)]


def leaping(at):
    lean, left, left_ahead, right, right_ahead, *arms = between(LEAP, at)
    return in_the_air(STOOD, lean, ((left, left_ahead), (right, right_ahead)), arms)


def falling(at):
    sway = wave(at)
    knees = ((0.10 + 0.01 * sway, 0.02), (0.17 - 0.015 * sway, 0.14))
    return in_the_air(STOOD, 6 + sway, knees, (52 + 5 * sway, 22, 42))


def landing(at):
    """Both feet stay where they come down, and the hips sink and rise over them."""
    low, lean, out, forward, bent = between(
        [(0, 0.035, 7, 48, 18, 38), (0.28, 0.15, 17, 30, 26, 46), (1, 0, 0, 8, 0, 18)], at)
    hips = (0, STOOD - low, -0.35 * low)
    turns = {"hips": turn(X, lean), "spine": turn(X, lean * 1.3), "chest": turn(X, 2 + lean * 1.6),
             "neck": turn(X, 3), "head": turn(X, -lean * 0.3)}
    for side, sign in (("l", 1), ("r", -1)):
        bend_leg(turns, hips, side, (sign * 0.095, ANKLE, 0.0), 0, 0, sign * 9)
        upper = times(turn(Z, sign * out), turn(X, -forward))
        turns[f"upperarm_{side}"] = upper
        turns[f"forearm_{side}"] = times(upper, times(turn(Y, -sign * 18), turn(X, -bent)))
        turns[f"hand_{side}"] = times(turns[f"forearm_{side}"], turn(X, -6))
    return pose_of(turns, hips)


# A ladder ahead: how far off it is, how high it is climbed in two steps, and the share of that time
# in which a hand or a foot is on a rung. The body goes up, so what is on a rung goes down here.
LADDER, CLIMB, ON_RUNG = 0.27, 0.6, 0.62


def on_ladder(at, low, out):
    """How high something is that takes a rung, goes down with it and lets go for the next."""
    at %= 1
    if at < ON_RUNG:
        return low + CLIMB * (ON_RUNG - at), LADDER
    share = (at - ON_RUNG) / (1 - ON_RUNG)
    return low + CLIMB * ON_RUNG * smooth(share), LADDER - out * math.sin(math.pi * share)


def climbing(at):
    sway = wave(at - ON_RUNG / 2 + 0.25)
    hips = (0.02 * sway, 0.90, 0.0)
    turns = {"hips": times(turn(Y, 3 * sway), turn(Z, -4 * sway)), "spine": turn(X, 3),
             "chest": times(turn(X, 4), turn(Z, 3 * sway)), "neck": turn(X, -6), "head": turn(X, -9)}
    chest = add(add(hips, rotate(turns["hips"], BONES["spine"][1])),
                rotate(turns["spine"], BONES["chest"][1]))
    for side, sign, late in (("l", 1, 0.0), ("r", -1, 0.5)):
        height, off = on_ladder(at + late, 0.20, 0.13)
        # The ball of the foot is on the rung.
        ankle = (sign * 0.10, height + ANKLE, off - BALL)
        bend_leg(turns, hips, side, ankle, 6, 0, sign * 14)
        height, off = on_ladder(at + late + 0.5, 1.28, 0.10)
        top = add(chest, rotate(turns["chest"], BONES[f"upperarm_{side}"][1]))
        wrist = (sign * 0.17, height, off - 0.05)
        bones, lengths = (f"upperarm_{side}", f"forearm_{side}"), (0.255, 0.235)
        bend_two(turns, bones, lengths, top, wrist, (sign * 0.8, -1, -0.5))
        turns[f"hand_{side}"] = turn(X, -160)
    return pose_of(turns, hips)


# ------------------------------------------------------------------------------------------- shape
class Body:
    """Closed shapes made of rings, each vertex following up to four bones."""

    def __init__(self):
        self.parts = {}

    def tube(self, color, rings, around=16, closed=True):
        """A skin over `rings`: middle, half width, half depth, and the bones that carry each,
        which may depend on how far to the left a vertex is."""
        spots, bones = [], []
        for middle, wide, deep, carried in rings:
            for step in range(around):
                turned = math.tau * step / around
                spots.append(add(middle, (wide * math.sin(turned), 0, deep * math.cos(turned))))
                bones.append(carried(math.sin(turned)) if callable(carried) else carried)
        faces = []
        for ring in range(len(rings) - 1):
            for step in range(around):
                a = ring * around + step
                b = ring * around + (step + 1) % around
                faces += [(a, b, b + around), (a, b + around, a + around)]
        if closed:
            for ring, order in ((0, -1), (len(rings) - 1, 1)):
                spots.append(rings[ring][0])
                bones.append(bones[ring * around])
                hub = len(spots) - 1
                for step in range(around):
                    a, b = ring * around + step, ring * around + (step + 1) % around
                    faces.append((a, b, hub)[::order])
        self.add(color, spots, bones, faces)

    def ball(self, color, middle, size, carried, around=16, shown=lambda way: 1):
        """An ellipsoid. Where `shown` is 0 it sinks, below what it covers."""
        rows = around // 2
        spots, faces = [], []
        for row in range(rows + 1):
            down = math.pi * (row / rows - 0.5)
            for step in range(around):
                turned = math.tau * step / around
                way = (math.cos(down) * math.sin(turned), math.sin(down),
                       math.cos(down) * math.cos(turned))
                deep = 0.86 + 0.14 * shown(way)
                spots.append(tuple(m + s * w * deep for m, s, w in zip(middle, size, way)))
        for row in range(rows):
            for step in range(around):
                a, b = row * around + step, row * around + (step + 1) % around
                faces += [(a, b, b + around), (a, b + around, a + around)]
        self.add(color, spots, [carried] * len(spots), faces)

    def add(self, color, spots, bones, faces):
        faces = [f for f in faces if len({tuple(round(x, 6) for x in spots[c]) for c in f}) == 3]
        # A shape whose rings go down is inside out, and holds less than nothing.
        inside = spots[0]
        holds = sum(
            sum(x * y for x, y in zip(sub(spots[a], inside),
                                      cross(sub(spots[b], inside), sub(spots[c], inside))))
            for a, b, c in faces)
        if holds < 0:
            faces = [face[::-1] for face in faces]
        # Vertices in one place share one normal.
        normals = {}
        key = [tuple(round(x, 5) for x in spot) for spot in spots]
        for a, b, c in faces:
            face = cross(sub(spots[b], spots[a]), sub(spots[c], spots[a]))
            for corner in (a, b, c):
                normals[key[corner]] = add(normals.get(key[corner], (0, 0, 0)), face)
        part = self.parts.setdefault(color, ([], []))
        first = len(part[0])
        part[0].extend((spot, unit(normals.get(place, Y)), carried)
                       for spot, place, carried in zip(spots, key, bones))
        part[1].extend(corner + first for face in faces for corner in face)


def resting():
    """Where each bone is at rest."""
    places = {}
    for name, (parent, at) in BONES.items():
        places[name] = add(places[parent], at) if parent else at
    return places


def person():
    at = resting()
    body = Body()

    def over(name, dx=0.0, dy=0.0, dz=0.0):
        return add(at[name], (dx, dy, dz))

    # The coat. Each side of its skirt swings with the thigh below it.
    def skirt(down):
        def carried(left):
            left = smooth(0.5 + 1.1 * left)
            return {"hips": 1 - down, "thigh_l": down * left, "thigh_r": down * (1 - left)}
        return carried

    body.tube("coat", [
        (over("hips", dy=-0.235, dz=-0.004), 0.168, 0.137, skirt(0.88)),
        (over("hips", dy=-0.245, dz=-0.004), 0.186, 0.155, skirt(0.88)),
        (over("hips", dy=-0.23, dz=-0.004), 0.190, 0.158, skirt(0.88)),
        (over("hips", dy=-0.12, dz=-0.004), 0.172, 0.142, skirt(0.72)),
        (over("hips", dy=-0.05), 0.160, 0.130, skirt(0.42)),
        (over("hips", dy=0.01), 0.150, 0.118, skirt(0.12)),
        (over("hips", dy=0.09), 0.137, 0.105, {"hips": 0.5, "spine": 0.5}),
        (over("spine", dy=0.09), 0.145, 0.110, {"spine": 0.7, "chest": 0.3}),
        (over("chest", dy=0.03), 0.164, 0.121, {"spine": 0.2, "chest": 0.8}),
        (over("chest", dy=0.105), 0.176, 0.120, {"chest": 1}),
        (over("chest", dy=0.165, dz=-0.004), 0.166, 0.106, {"chest": 1}),
        (over("chest", dy=0.205, dz=-0.006), 0.125, 0.088, {"chest": 1}),
        (over("chest", dy=0.232, dz=-0.004), 0.070, 0.066, {"chest": 0.8, "neck": 0.2}),
    ], around=24)
    body.tube("trim", [
        (over("hips", dy=0.066), 0.142, 0.110, {"hips": 0.6, "spine": 0.4}),
        (over("hips", dy=0.070), 0.149, 0.117, {"hips": 0.6, "spine": 0.4}),
        (over("hips", dy=0.106), 0.146, 0.114, {"hips": 0.5, "spine": 0.5}),
        (over("hips", dy=0.110), 0.139, 0.107, {"hips": 0.5, "spine": 0.5}),
    ], around=24)
    # A scarf, wound round, with its end down the front.
    neck = {"chest": 0.55, "neck": 0.45}
    body.tube("trim", [
        (over("neck", dy=-0.050, dz=0.004), 0.070, 0.068, neck),
        (over("neck", dy=-0.045, dz=0.006), 0.106, 0.098, neck),
        (over("neck", dy=-0.012, dz=0.010), 0.117, 0.108, neck),
        (over("neck", dy=0.022, dz=0.010), 0.106, 0.098, neck),
        (over("neck", dy=0.040, dz=0.006), 0.078, 0.076, neck),
        (over("neck", dy=0.030, dz=0.004), 0.050, 0.050, neck),
    ], around=20)
    body.tube("trim", [
        (over("neck", dx=0.040, dy=0.000, dz=0.092), 0.028, 0.018, neck),
        (over("neck", dx=0.046, dy=-0.055, dz=0.116), 0.034, 0.015, {"chest": 1}),
        (over("neck", dx=0.052, dy=-0.13, dz=0.128), 0.038, 0.012, {"chest": 1}),
        (over("neck", dx=0.056, dy=-0.20, dz=0.134), 0.042, 0.010, {"chest": 1}),
    ], around=10)

    # The head: a face, a nose, eyes and hair. It is a little large, which reads from afar.
    head = {"head": 1}
    body.tube("skin", [
        (over("neck", dy=-0.03), 0.046, 0.046, {"neck": 1}),
        (over("head", dy=0.03, dz=-0.004), 0.046, 0.048, {"neck": 0.5, "head": 0.5}),
    ])
    face = over("head", dy=0.125, dz=0.012)

    def ball(color, spot, size, **more):
        body.ball(color, add(face, scale(spot, 1.12)), scale(size, 1.12), head, **more)

    ball("skin", (0, 0, 0), (0.092, 0.118, 0.104), around=24)
    ball("skin", (0, -0.018, 0.102), (0.014, 0.020, 0.018), around=8)
    for sign in (1, -1):
        ball("eyes", (sign * 0.035, 0.010, 0.092), (0.0105, 0.0155, 0.009), around=10)
        ball("skin", (sign * 0.092, -0.008, -0.004), (0.012, 0.024, 0.017), around=8)

    # The hair comes down to the brow, round the ears and to the nape.
    def hairline(way):
        side = smooth((way[2] + 0.35) / 0.5)
        return smooth((way[1] - (0.42 * side - 0.62 * (1 - side))) / 0.14)

    ball("hair", (0, 0.012, -0.010), (0.104, 0.124, 0.116), around=32, shown=hairline)
    ball("hair", (0.028, 0.088, 0.062), (0.062, 0.032, 0.044), around=16)

    for side, sign in (("l", 1), ("r", -1)):
        upper, fore, hand = (f"{bone}_{side}" for bone in ("upperarm", "forearm", "hand"))
        body.tube("coat", [
            (over(upper, dx=-sign * 0.052, dy=0.050), 0.024, 0.030, {"chest": 0.8, upper: 0.2}),
            (over(upper, dx=-sign * 0.030, dy=0.040), 0.046, 0.050, {"chest": 0.6, upper: 0.4}),
            (over(upper, dx=-sign * 0.012, dy=0.018), 0.055, 0.058, {"chest": 0.35, upper: 0.65}),
            (over(upper, dx=-sign * 0.003, dy=-0.022), 0.054, 0.057, {"chest": 0.1, upper: 0.9}),
            (over(upper, dy=-0.10), 0.047, 0.051, {upper: 1}),
            (over(upper, dy=-0.215), 0.042, 0.045, {upper: 0.8, fore: 0.2}),
            (over(fore, dy=0.0), 0.041, 0.043, {upper: 0.5, fore: 0.5}),
            (over(fore, dy=-0.04), 0.041, 0.043, {upper: 0.15, fore: 0.85}),
            (over(fore, dy=-0.15), 0.040, 0.043, {fore: 1}),
            (over(fore, dy=-0.205), 0.043, 0.046, {fore: 1}),
            (over(fore, dy=-0.198), 0.030, 0.033, {fore: 1}),
        ])
        body.tube("skin", [
            (over(fore, dy=-0.17), 0.024, 0.026, {fore: 1}),
            (over(hand, dy=0.0), 0.021, 0.028, {fore: 0.4, hand: 0.6}),
            (over(hand, dy=-0.035), 0.022, 0.040, {hand: 1}),
            (over(hand, dy=-0.075), 0.021, 0.041, {hand: 1}),
            (over(hand, dy=-0.115), 0.018, 0.035, {hand: 1}),
            (over(hand, dy=-0.135), 0.010, 0.020, {hand: 1}),
        ], around=12)
        body.ball("skin", over(hand, dx=-sign * 0.004, dy=-0.052, dz=0.040), (0.012, 0.030, 0.014),
                  {hand: 1}, around=8)

        thigh, shin, foot, toe = (f"{bone}_{side}" for bone in ("thigh", "shin", "foot", "toe"))
        body.tube("trousers", [
            (over(thigh, dy=0.02), 0.040, 0.060, {"hips": 0.6, thigh: 0.4}),
            (over(thigh, dy=-0.07), 0.046, 0.064, {"hips": 0.25, thigh: 0.75}),
            (over(thigh, dy=-0.17), 0.060, 0.074, {thigh: 1}),
            (over(thigh, dy=-0.24), 0.066, 0.074, {thigh: 1}),
            (over(thigh, dy=-0.33), 0.058, 0.064, {thigh: 0.95, shin: 0.05}),
            (over(shin, dy=0.03), 0.053, 0.059, {thigh: 0.65, shin: 0.35}),
            (over(shin, dy=-0.03), 0.052, 0.058, {thigh: 0.35, shin: 0.65}),
            (over(shin, dy=-0.10, dz=-0.006), 0.052, 0.058, {thigh: 0.05, shin: 0.95}),
            (over(shin, dy=-0.24, dz=-0.006), 0.046, 0.050, {shin: 1}),
        ])
        body.tube("boots", [
            (over(shin, dy=-0.180, dz=-0.007), 0.046, 0.050, {shin: 1}),
            (over(shin, dy=-0.172, dz=-0.007), 0.060, 0.066, {shin: 1}),
            (over(shin, dy=-0.195, dz=-0.007), 0.062, 0.068, {shin: 1}),
            (over(shin, dy=-0.205, dz=-0.007), 0.055, 0.061, {shin: 1}),
            (over(shin, dy=-0.30, dz=-0.004), 0.048, 0.054, {shin: 1}),
            (over(foot, dy=0.045, dz=-0.002), 0.046, 0.053, {shin: 0.6, foot: 0.4}),
            (over(foot, dy=0.005, dz=0.004), 0.046, 0.060, {shin: 0.15, foot: 0.85}),
            (over(foot, dy=-0.030, dz=0.000), 0.046, 0.066, {foot: 1}),
        ])
        # The foot runs forward, so its rings stand on their edges.
        self_rings = [
            (-0.078, 0.022, 0.020, 0.036), (-0.070, 0.036, 0.034, 0.040),
            (-0.030, 0.045, 0.046, 0.046), (0.030, 0.045, 0.047, 0.047),
            (0.080, 0.049, 0.036, 0.036), (0.125, 0.052, 0.030, 0.030),
            (0.165, 0.049, 0.026, 0.026), (0.198, 0.036, 0.020, 0.021), (0.212, 0.018, 0.010, 0.016),
        ]
        spots, bones, faces = [], [], []
        around = 14
        for z, wide, high, middle in self_rings:
            by_toe = smooth((z - 0.095) / 0.06)
            for step in range(around):
                turned = math.tau * step / around
                # Flat below, round above.
                y = max(middle + high * math.sin(turned), 0.002) - ANKLE
                spots.append(over(foot, dx=wide * math.cos(turned), dy=y, dz=z))
                bones.append({foot: 1 - by_toe, toe: by_toe})
        for ring in range(len(self_rings) - 1):
            for step in range(around):
                a, b = ring * around + step, ring * around + (step + 1) % around
                faces += [(a, b, b + around), (a, b + around, a + around)]
        for ring, flip in ((0, True), (len(self_rings) - 1, False)):
            z, _, _, middle = self_rings[ring]
            spots.append(over(foot, dy=middle - ANKLE, dz=z))
            bones.append(bones[ring * around])
            for step in range(around):
                a, b = ring * around + step, ring * around + (step + 1) % around
                faces.append((b, a, len(spots) - 1) if flip else (a, b, len(spots) - 1))
        body.add("boots", spots, bones, faces)
    return body


def cloak():
    """A sheet round the shoulders, open in front. Its mesh is called Cloak, so in a game it is
    cloth: it hangs from its top edge and stays outside the body. From far away it follows the bones
    given here."""
    # The height of each hoop, its half width and depth, and how far round from the back it goes.
    hoops = [(1.475, 0.105, 0.105, 135), (1.445, 0.170, 0.125, 123), (1.395, 0.245, 0.150, 112),
             (1.250, 0.275, 0.175, 106), (0.900, 0.300, 0.220, 103), (0.300, 0.370, 0.310, 100)]
    across, down = 32, 40
    ways = [0.0]
    for (a, b) in zip(hoops, hoops[1:]):
        out = (b[1] - a[1] + b[2] - a[2]) / 2
        ways.append(ways[-1] + math.hypot(b[0] - a[0], out))
    spots, bones, faces = [], [], []
    for row in range(down + 1):
        way = ways[-1] * row / down
        part = next(i for i in range(len(hoops) - 1) if way <= ways[i + 1] + 1e-9)
        share = (way - ways[part]) / (ways[part + 1] - ways[part])
        pairs = zip(hoops[part], hoops[part + 1])
        high, wide, deep, round_to = (a + (b - a) * share for a, b in pairs)
        waist, leg = smooth((1.30 - high) / 0.35), smooth((0.95 - high) / 0.35)
        for step in range(across + 1):
            turned = math.radians(round_to) * (2 * step / across - 1)
            spots.append((wide * math.sin(turned), high, -deep * math.cos(turned)))
            left = smooth(0.5 + 1.1 * math.sin(turned))
            bones.append({"chest": 1 - waist, "hips": waist * (1 - 0.6 * leg),
                          "thigh_l": 0.6 * leg * left, "thigh_r": 0.6 * leg * (1 - left)})
            if row and step:
                b = len(spots) - 1
                a, c, d = b - 1, b - across - 1, b - across - 2
                faces += [(a, b, c), (a, c, d)]
    body = Body()
    body.add("cloak", spots, bones, faces)
    return body


# -------------------------------------------------------------------------------------------- file
def write(path, meshes, clips):
    data = bytearray()
    views, accessors = [], []

    def store(values, kind, form="f", bounds=False):
        while len(data) % 4:
            data.append(0)
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}[kind]
        flat = [x for value in values for x in (value if width > 1 else (value,))]
        views.append({"buffer": 0, "byteOffset": len(data),
                      "byteLength": len(flat) * struct.calcsize(form)})
        data.extend(struct.pack(f"<{len(flat)}{form}", *flat))
        accessor = {"bufferView": len(views) - 1, "count": len(values), "type": kind,
                    "componentType": {"f": 5126, "B": 5121, "I": 5125}[form]}
        if bounds:
            columns = [flat[axis::width] for axis in range(width)]
            accessor["min"] = [min(column) for column in columns]
            accessor["max"] = [max(column) for column in columns]
        accessors.append(accessor)
        return len(accessors) - 1

    primitives, materials = {name: [] for name in meshes}, []
    parts = [(name, *part) for name, body in meshes.items() for part in body.parts.items()]
    for name, color, (vertices, corners) in parts:
        carried = [sorted(bones.items(), key=lambda pair: -pair[1])[:4] for _, _, bones in vertices]
        carried = [pairs + [(NAMES[0], 0.0)] * (4 - len(pairs)) for pairs in carried]
        linear = [((c / 255 + 0.055) / 1.055) ** 2.4 for c in COLORS[color]]
        materials.append({"name": color, "pbrMetallicRoughness": {
            "baseColorFactor": [*linear, 1], "metallicFactor": 0,
            "roughnessFactor": 0.25 if color == "eyes" else 0.55 if color == "boots" else 0.85},
            # A sheet is seen from both sides.
            "doubleSided": color == "cloak"})
        primitives[name].append({"material": len(materials) - 1, "attributes": {
            "POSITION": store([spot for spot, _, _ in vertices], "VEC3", bounds=True),
            "NORMAL": store([normal for _, normal, _ in vertices], "VEC3"),
            "JOINTS_0": store([[NAMES.index(n) if w else 0 for n, w in p] for p in carried],
                              "VEC4", "B"),
            "WEIGHTS_0": store([[w for _, w in p] for p in carried], "VEC4"),
        }, "indices": store(corners, "SCALAR", "I")})

    nodes = []
    for name, (_, place) in BONES.items():
        nodes.append({"name": name, "translation": place})
        children = [NAMES.index(child) for child, (parent, _) in BONES.items() if parent == name]
        if children:
            nodes[-1]["children"] = children
    nodes += [{"name": name, "mesh": mesh, "skin": 0} for mesh, name in enumerate(meshes)]
    unbound = [(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, *scale(at, -1), 1) for at in resting().values()]
    skin = {"joints": list(range(len(NAMES))), "inverseBindMatrices": store(unbound, "MAT4")}

    animations = []
    for name, seconds, pose in clips:
        count = round(seconds * KEYS_A_SECOND)
        poses = [pose(step / count) for step in range(count + 1)]
        times_at = store([seconds * step / count for step in range(count + 1)], "SCALAR", bounds=True)
        samplers = [{"input": times_at, "output": store([hips for hips, _ in poses], "VEC3")}]
        channels = [{"sampler": 0, "target": {"node": 0, "path": "translation"}}]
        for node, bone in enumerate(NAMES):
            turns = [local[bone] for _, local in poses]
            samplers.append({"input": times_at, "output": store(turns, "VEC4")})
            channels.append({"sampler": len(samplers) - 1,
                             "target": {"node": node, "path": "rotation"}})
        animations.append({"name": name, "samplers": samplers, "channels": channels})

    while len(data) % 4:
        data.append(0)
    document = {
        "asset": {"version": "2.0", "generator": "person.py"},
        "scene": 0, "scenes": [{"nodes": [0, *range(len(NAMES), len(nodes))]}], "nodes": nodes,
        "meshes": [{"primitives": parts} for parts in primitives.values()],
        "materials": materials, "skins": [skin],
        "animations": animations, "accessors": accessors, "bufferViews": views,
        "buffers": [{"byteLength": len(data)}],
    }
    text = json.dumps(document, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    size = 12 + 8 + len(text) + 8 + len(data)
    path.write_bytes(struct.pack("<4sII", b"glTF", 2, size)
                     + struct.pack("<I4s", len(text), b"JSON") + text
                     + struct.pack("<I4s", len(data), b"BIN\0") + bytes(data))


if __name__ == "__main__":
    write(Path(__file__).with_name("person.glb"), {"body": person(), "Cloak": cloak()}, [
        ("Idle", IDLE_SECONDS, idling),
        ("Walk", WALK.seconds, lambda at: going(WALK, at)),
        ("Run", RUN.seconds, lambda at: going(RUN, at)),
        ("Jump_Start", 0.5, leaping),
        ("Fall", 1.2, falling),
        ("Land", 0.45, landing),
        ("Climb", 1.1, climbing),
        ("Crouch_Idle", IDLE_SECONDS, doing(CROUCHED, breath=1)),
        ("Crouch_Walk", CROUCH.seconds, lambda at: going(CROUCH, at)),
        ("Wave", 1.9, doing(WAVE)),
        ("Take", 1.0, doing(TAKE)),
        ("Carry", 0.1, doing(CARRY)),
    ])
