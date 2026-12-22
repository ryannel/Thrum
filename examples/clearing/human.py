"""Small native human rig fixture (ANIMATION WP13): a 20-joint human rig with a skinned mesh,
an idle, a chair-rise activity, a two-step walk gait and a 30-degree gaze activity.
`generate.py` writes `human.thanim` and `human.thloco` into `examples/clearing/assets/`.
The independent second evaluator `eval_native_rig.py` reads those sources and writes
`examples/clearing/human-samples.json`."""
import json
import math

from generate import COAT, IDENT, ONE, axis_quat, qinv, qmul, quat, smooth, solve

THIGH, SHIN = 0.42, 0.41
ANKLE = 0.05
HIP_Z = 0.10
SIDES = (("left", -1), ("right", 1))
FOOT_NAMES = ("left", "right")

# Two steps = one full walk cycle: stance 0.60, step 0.36 m -> exact 0.60 m stride over 1.6 s
# (96 frames at 60 Hz, 0.375 m/s).
WALK = dict(
    cycle=1.6,
    frames=96,
    stance=0.60,
    step=0.36,
    lift=0.09,
    lean=-0.05,
    pelvis=0.915,
    arm=0.28,
    elbow=0.22,
)
# Phase (0.10, 0.60) begins in double support with both feet on the floor: left planted at
# x = +0.12 m and right at x = -0.18 m at the exact onset of its full swing arc, matching
# `standing_pose` so starting from idle lifts the right foot cleanly with no floor slide and
# stopping at cycle end leaves both feet planted.
PHASES = (0.10, 0.60)
STAND_FEET_X = (
    WALK["step"] * (0.5 - PHASES[0] / WALK["stance"]),
    WALK["step"] * (0.5 - PHASES[1] / WALK["stance"]),
)

IDLE_CYCLE = 2.0
IDLE_FRAMES = 60
IDLE_PELVIS = WALK["pelvis"]
IDLE_LEAN = WALK["lean"]
# The walk gait engages after 3 ticks (0.05 s at 60 Hz) of start-up acceleration, when the
# body has moved `WALK_START_X` along +X. Shifting the standing feet of `chair-rise` and `idle`
# forward by that distance puts the planted feet on `walk` frame 0's exact world positions at
# the moment `walk` engages.
WALK_START_X = 0.05 * WALK["step"] / (WALK["stance"] * WALK["cycle"])


def walk_arms(p):
    return tuple(
        (
            -WALK["arm"] * math.cos(math.tau * (p + phase)) * 0.9,
            WALK["elbow"] + 0.12 * (1.0 - math.cos(math.tau * (p + phase))),
        )
        for phase in PHASES
    )


def walk_sway(p):
    return -0.020 * math.sin(math.tau * (p + 0.12))


WALK_ARMS_0 = walk_arms(0.0)
WALK_SWAY_0 = walk_sway(0.0)

CHAIR_RISE_DURATION = 1.6
CHAIR_RISE_FRAMES = 49  # 0..=48 (30 Hz): 0.0, 0.4, 0.8, 1.2, 1.6 are exact keyframes.
SEATED_PELVIS_X = -0.22
SEATED_PELVIS_Y = 0.54

GAZE_DURATION = 1.2
GAZE_FRAMES = 37  # 0..=36 (30 Hz): 0.0, 0.3, 0.6, 0.9, 1.2 are exact keyframes.
GAZE_YAW = math.radians(30.0)

BENDS = (("spine", 0.30, 0.20), ("chest", 0.35, 0.25), ("neck", 0.20, 0.20))
LOOK = (("neck", 0.40, 0.45), ("head", 0.60, 0.65))

SHIRT, TROUSERS, BOOTS, SKIN, HAIR = 7, 5, 6, 3, 6


class HumanRig:
    def __init__(self):
        self.joints, self.vertices, self.triangles = [], [], []
        self.index = {}

    def joint(self, name, parent, offset):
        self.index[name] = len(self.joints)
        self.joints.append(
            dict(
                name=name,
                parent=None if parent is None else self.index[parent],
                rest=[offset, IDENT, ONE],
            )
        )

    def model(self, name):
        p, j = [0.0, 0.0, 0.0], self.joints[self.index[name]]
        while j is not None:
            p = [a + b for a, b in zip(p, j["rest"][0], strict=True)]
            j = None if j["parent"] is None else self.joints[j["parent"]]
        return p

    def ellipsoid(self, joint, centre, radii, colour, sides=12, rings=8):
        start = len(self.vertices)
        index = self.index[joint]
        for k in range(rings):
            theta = 0.001 + k / (rings - 1) * (math.pi - 0.002)
            for j in range(sides):
                phi = 2 * math.pi * j / sides
                y = math.cos(theta)
                x = math.sin(theta) * math.cos(phi)
                z = math.sin(theta) * math.sin(phi)
                position = (
                    centre[0] + x * radii[0],
                    centre[1] + y * radii[1],
                    centre[2] + z * radii[2],
                )
                normal = (x / radii[0], y / radii[1], z / radii[2])
                n = math.sqrt(sum(c * c for c in normal))
                u = (colour + 0.5) / len(COAT)
                v = 0.15 + 0.7 * (
                    (math.sin(position[0] * 19 + position[1] * 31 + position[2] * 27) + 1) / 2
                )
                self.vertices.append(
                    dict(
                        position=position,
                        normal=[c / n for c in normal],
                        uv=[u, v],
                        joints=[index, 0, 0, 0],
                        weights=[1.0, 0.0, 0.0, 0.0],
                    )
                )
        for k in range(rings - 1):
            for j in range(sides):
                a = start + k * sides + j
                b = start + k * sides + (j + 1) % sides
                self.triangles.extend([[a, b, a + sides], [a + sides, b, b + sides]])

    def segment(self, joint, child, radius, colour, overlap=0.025):
        top, bottom = self.model(joint), self.model(child)
        centre = [(a + b) / 2 for a, b in zip(top, bottom, strict=True)]
        half = abs(top[1] - bottom[1]) / 2 + overlap
        self.ellipsoid(joint, centre, (radius[0], half, radius[1]), colour)


def build():
    r = HumanRig()
    # 20 joints: root, pelvis, spine, chest, neck, head, 2*(shoulder+3 arm), 2*(3 leg).
    r.joint("root", None, [0.0, 0.0, 0.0])
    r.joint("pelvis", "root", [0.0, ANKLE + SHIN + THIGH + 0.05, 0.0])
    r.joint("spine", "pelvis", [0.0, 0.12, 0.0])
    r.joint("chest", "spine", [0.0, 0.24, 0.0])
    r.joint("neck", "chest", [0.0, 0.22, 0.0])
    r.joint("head", "neck", [0.0, 0.10, 0.0])
    for side, s in SIDES:
        r.joint(f"shoulder-{side}", "chest", [0.0, 0.18, s * 0.09])
        r.joint(f"arm-{side}/upper", f"shoulder-{side}", [0.0, -0.01, s * 0.11])
        r.joint(f"arm-{side}/lower", f"arm-{side}/upper", [0.0, -0.28, 0.0])
        r.joint(f"arm-{side}/hand", f"arm-{side}/lower", [0.0, -0.25, 0.0])
    for side, s in SIDES:
        r.joint(f"leg-{side}/thigh", "pelvis", [0.0, -0.05, s * HIP_Z])
        r.joint(f"leg-{side}/shin", f"leg-{side}/thigh", [0.0, -THIGH, 0.0])
        r.joint(f"leg-{side}/foot", f"leg-{side}/shin", [0.0, -SHIN, 0.0])
    assert len(r.joints) == 20, f"expected 20 joints, got {len(r.joints)}"

    pelvis = r.model("pelvis")
    r.ellipsoid("pelvis", [pelvis[0], pelvis[1] - 0.01, 0.0], (0.115, 0.095, 0.165), TROUSERS)
    spine = r.model("spine")
    r.ellipsoid("spine", [spine[0], spine[1] + 0.10, 0.0], (0.11, 0.145, 0.155), SHIRT)
    chest = r.model("chest")
    r.ellipsoid("chest", [chest[0] + 0.005, chest[1] + 0.08, 0.0], (0.12, 0.165, 0.195), SHIRT)
    neck = r.model("neck")
    r.ellipsoid("neck", [neck[0], neck[1] + 0.035, 0.0], (0.048, 0.068, 0.048), SKIN)
    head = r.model("head")
    r.ellipsoid("head", [head[0] + 0.012, head[1] + 0.10, 0.0], (0.095, 0.115, 0.088), SKIN, sides=14, rings=10)
    r.ellipsoid("head", [head[0] - 0.015, head[1] + 0.145, 0.0], (0.098, 0.085, 0.092), HAIR)
    r.ellipsoid("head", [head[0] + 0.102, head[1] + 0.088, 0.0], (0.024, 0.028, 0.018), SKIN, sides=8, rings=5)

    for side, s in SIDES:
        sh = r.model(f"shoulder-{side}")
        r.ellipsoid(f"shoulder-{side}", [sh[0], sh[1] - 0.005, sh[2] + s * 0.055], (0.055, 0.052, 0.075), SHIRT)
        r.segment(f"arm-{side}/upper", f"arm-{side}/lower", (0.044, 0.044), SHIRT)
        r.segment(f"arm-{side}/lower", f"arm-{side}/hand", (0.036, 0.036), SKIN)
        hand = r.model(f"arm-{side}/hand")
        r.ellipsoid(f"arm-{side}/hand", [hand[0] + 0.01, hand[1] - 0.055, hand[2]], (0.028, 0.065, 0.032), SKIN)
        r.segment(f"leg-{side}/thigh", f"leg-{side}/shin", (0.072, 0.072), TROUSERS)
        r.segment(f"leg-{side}/shin", f"leg-{side}/foot", (0.052, 0.052), TROUSERS, overlap=0.02)
        foot = r.model(f"leg-{side}/foot")
        # Foot sole rests cleanly at y = 0.0 (ANKLE = 0.05, centre y = 0.035, radius y = 0.035).
        r.ellipsoid(f"leg-{side}/foot", [foot[0] + 0.055, foot[1] - 0.015, foot[2]], (0.125, 0.035, 0.052), BOOTS)
    return r


def leg_pose(r, pose, pelvis, side, target, toe):
    thigh = r.index[f"leg-{side}/thigh"]
    shin, foot = thigh + 1, thigh + 2
    hip = [p + o for p, o in zip(pelvis, r.joints[thigh]["rest"][0], strict=True)]
    d = [t - h for t, h in zip(target, hip, strict=True)]
    roll = -math.atan2(d[2], -d[1])
    reach = math.hypot(d[1], d[2])
    a, b = solve(d[0], -reach, THIGH, SHIN, 1)
    thigh_rot = qmul(axis_quat((1, 0, 0), roll), quat(a))
    shin_rot = quat(b)
    pose[thigh] = [r.joints[thigh]["rest"][0], thigh_rot, ONE]
    pose[shin] = [r.joints[shin]["rest"][0], shin_rot, ONE]
    pose[foot] = [r.joints[foot]["rest"][0], qmul(qinv(qmul(thigh_rot, shin_rot)), quat(toe)), ONE]


def body_pose(r, feet, pelvis_xyz, lean, arms, look_pitch=(0.0, 0.0), look_yaw=(0.0, 0.0), breath=0.0):
    px, py, pz = pelvis_xyz
    # Keep pelvis within reach of both ankles with a slight knee bend.
    for (x, y, z, _), (_, s) in zip(feet, SIDES, strict=True):
        dx = x - px
        dz = z - (s * HIP_Z + pz)
        horizontal = math.hypot(dx, dz)
        most = (THIGH + SHIN) * 0.985
        py = min(py, y + math.sqrt(max(0.0, most * most - horizontal * horizontal)) + 0.05)

    pose = [j["rest"] for j in r.joints]
    pelvis = [px, py, pz]
    pose[r.index["pelvis"]] = [pelvis, IDENT, ONE]
    pose[r.index["spine"]] = [r.joints[r.index["spine"]]["rest"][0], quat(0.4 * lean), ONE]
    pose[r.index["chest"]] = [r.joints[r.index["chest"]]["rest"][0], quat(0.6 * lean + breath), ONE]

    neck_pitch = -0.55 * lean + look_pitch[0] - breath
    head_pitch = -0.45 * lean + look_pitch[1]
    neck_rot = qmul(axis_quat((0, 1, 0), look_yaw[0]), quat(neck_pitch))
    head_rot = qmul(axis_quat((0, 1, 0), look_yaw[1]), quat(head_pitch))
    pose[r.index["neck"]] = [r.joints[r.index["neck"]]["rest"][0], neck_rot, ONE]
    pose[r.index["head"]] = [r.joints[r.index["head"]]["rest"][0], head_rot, ONE]

    for (side, s), (swing, elbow) in zip(SIDES, arms, strict=True):
        upper = r.index[f"arm-{side}/upper"]
        out = axis_quat((1, 0, 0), s * 0.08)
        pose[upper] = [r.joints[upper]["rest"][0], qmul(out, quat(swing - 0.4 * lean)), ONE]
        pose[upper + 1] = [r.joints[upper + 1]["rest"][0], quat(elbow), ONE]
    for (side, _), (x, y, z, toe) in zip(SIDES, feet, strict=True):
        leg_pose(r, pose, pelvis, side, [x, y, z], toe)
    return pose


def standing_pose(r, breath=0.0, sway=0.0, look_yaw=(0.0, 0.0), foot_shift=0.0):
    feet = [
        (x + foot_shift, ANKLE, s * HIP_Z, 0.0)
        for x, (_, s) in zip(STAND_FEET_X, SIDES, strict=True)
    ]
    return body_pose(
        r,
        feet,
        (0.0, IDLE_PELVIS + 0.003 * breath, WALK_SWAY_0 + sway),
        IDLE_LEAN,
        WALK_ARMS_0,
        look_pitch=(0.0, 0.0),
        look_yaw=look_yaw,
        breath=0.010 * breath,
    )


def idle_clip(r):
    frames = []
    for k in range(IDLE_FRAMES):
        t = math.tau * k / IDLE_FRAMES
        frames.append(
            standing_pose(
                r,
                breath=math.sin(t),
                sway=0.003 * math.sin(t),
                foot_shift=WALK_START_X,
            )
        )
    return frames


def chair_rise_clip(r):
    """Rise from a seated pose on a chair to the exact first frame of `idle`."""
    frames = []
    feet = [
        (x + WALK_START_X, ANKLE, s * HIP_Z, 0.0)
        for x, (_, s) in zip(STAND_FEET_X, SIDES, strict=True)
    ]
    for k in range(CHAIR_RISE_FRAMES):
        u = k / (CHAIR_RISE_FRAMES - 1)
        s = smooth(u)
        px = SEATED_PELVIS_X * (1.0 - s)
        py = SEATED_PELVIS_Y + (IDLE_PELVIS - SEATED_PELVIS_Y) * s
        pz = WALK_SWAY_0 * s
        lean = IDLE_LEAN - 0.34 * math.sin(math.pi * s)
        arms = tuple(
            (0.48 * (1.0 - s) + w * s, 0.85 * (1.0 - s) + e * s)
            for w, e in WALK_ARMS_0
        )
        frames.append(body_pose(r, feet, (px, py, pz), lean, arms))
    return frames


def walk_foot(phase, g):
    stance, step = g["stance"], g["step"]
    if phase < stance:
        return step * (0.5 - phase / stance), 0.0, 0.0
    u = (phase - stance) / (1.0 - stance)
    speed = step / (stance * g["cycle"])
    ahead = step * (-0.5 + smooth(u)) - speed * g["cycle"] * (1.0 - stance) * u * (1.0 - u) * (1.0 - 2.0 * u)
    return ahead, g["lift"] * math.sin(math.pi * u) ** 2, 0.30 * math.sin(math.tau * u) * math.sin(math.pi * u)


def walk_clip(r, g):
    frames = []
    count = g["frames"]
    for k in range(count):
        p = k / count
        feet = []
        for (_, s), phase in zip(SIDES, PHASES, strict=True):
            ahead, lift, toe = walk_foot((p + phase) % 1.0, g)
            feet.append((ahead, ANKLE + lift, s * HIP_Z, toe))
        frames.append(
            body_pose(
                r,
                feet,
                (0.0, g["pelvis"], walk_sway(p)),
                g["lean"],
                walk_arms(p),
                look_pitch=(0.0, 0.02 * math.sin(2.0 * math.tau * p)),
            )
        )
    return frames


def gaze_clip(r):
    """Turn neck (0.4 share) and head (0.6 share) smoothly to 30 degrees left (+Y yaw)."""
    frames = []
    for k in range(GAZE_FRAMES):
        u = k / (GAZE_FRAMES - 1)
        turn = smooth(min(1.0, u / 0.75)) * GAZE_YAW
        frames.append(standing_pose(r, look_yaw=(LOOK[0][1] * turn, LOOK[1][1] * turn)))
    return frames


def write(assets, _folder):
    r = build()
    idle = idle_clip(r)
    rise = chair_rise_clip(r)
    walk = walk_clip(r, WALK)
    gaze = gaze_clip(r)
    names = [j["name"] for j in r.joints]
    clip = lambda duration, poses: dict(joints=names, duration=duration, poses=poses)

    loco = dict(
        clips={
            "idle": clip(IDLE_CYCLE, idle),
            "walk": clip(WALK["cycle"], walk),
            "chair-rise": clip(CHAIR_RISE_DURATION, rise),
            "gaze": clip(GAZE_DURATION, gaze),
        },
        idle="idle",
        gaits=[dict(clip="walk")],
        activities=[
            dict(name="chair-rise", clip="chair-rise", play="once"),
            dict(name="gaze", clip="gaze", play="once"),
        ],
        feet=[
            dict(name=side, chain=[f"leg-{side}/thigh", f"leg-{side}/shin", f"leg-{side}/foot"])
            for side, _ in SIDES
        ],
        bend=[dict(joint=j, share=share, limit=limit) for j, share, limit in BENDS],
        look=[dict(joint=j, share=share, limit=limit) for j, share, limit in LOOK],
        contacts={
            "chair-rise": {"left": [0.0, 1.0], "right": [0.0, 1.0]},
            "gaze": {"left": [0.0, 1.0], "right": [0.0, 1.0]},
        },
    )
    rig = dict(
        joints=r.joints,
        vertices=r.vertices,
        triangles=r.triangles,
        convention="in_place",
        duration=IDLE_CYCLE,
        poses=idle,
    )
    (assets / "human.thanim").write_text(json.dumps(rig, separators=(",", ":"), default=float) + "\n")
    (assets / "human.thloco").write_text(json.dumps(loco, separators=(",", ":"), default=float) + "\n")
