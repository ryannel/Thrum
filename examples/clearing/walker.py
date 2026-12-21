"""The clearing's two-legged fixture (ANIMATION WP8): an original, redistributable small rig with
an upright and a crouched locomotion set, each an idle and a walk, authored in place by a leg
solve over planted feet. `generate.py` writes it beside the roe as `walker.thanim` and
`walker.thloco`, and the generator's strides and contacts as `walker-authored.json`."""
import json
import math

from generate import COAT, ONE, IDENT, KEY_RATE, axis_quat, qinv, qmul, quat, smooth, solve

THIGH, SHIN = .42, .41
ANKLE = .07
HIP_Z = .1
# Left is -z for a body facing +x with +y up.
SIDES = (("left", -1), ("right", 1))
FOOT_NAMES = ("left", "right")
# Upright and crouched walks: cycle (s), stance share, foot travel in stance (m), lift (m),
# torso lean (rad, forward negative), highest pelvis (m), arm swing and elbow.
WALK = dict(cycle=1.05, stance=.62, step=.6, lift=.11, lean=-.05, pelvis=.925, arm=.32, elbow=.25)
CROUCH = dict(cycle=1.25, stance=.66, step=.4, lift=.085, lean=-.48, pelvis=.655, arm=.18, elbow=.9)
PHASES = (0.0, .5)
IDLE_CYCLE, CROUCH_IDLE_CYCLE = 2.4, 2.0
BENDS = (("spine", .3, .2), ("chest", .35, .25), ("neck", .2, .2))
LOOK = (("neck", .4, .6), ("head", .6, .8))


class Rig:
    def __init__(self):
        self.joints, self.vertices, self.triangles = [], [], []
        self.index = {}

    def joint(self, name, parent, offset):
        self.index[name] = len(self.joints)
        self.joints.append(dict(name=name, parent=None if parent is None else self.index[parent],
                                rest=[offset, IDENT, ONE]))

    def model(self, name):
        """A joint's rest position in model space."""
        p, j = [0.0, 0.0, 0.0], self.joints[self.index[name]]
        while j is not None:
            p = [a + b for a, b in zip(p, j["rest"][0], strict=True)]
            j = None if j["parent"] is None else self.joints[j["parent"]]
        return p

    def ellipsoid(self, joint, centre, radii, colour, sides=12, rings=8):
        start = len(self.vertices)
        index = self.index[joint]
        for k in range(rings):
            theta = .001 + k / (rings - 1) * (math.pi - .002)
            for j in range(sides):
                phi = 2 * math.pi * j / sides
                y, x, z = math.cos(theta), math.sin(theta) * math.cos(phi), math.sin(theta) * math.sin(phi)
                position = (centre[0] + x * radii[0], centre[1] + y * radii[1], centre[2] + z * radii[2])
                normal = (x / radii[0], y / radii[1], z / radii[2])
                n = math.sqrt(sum(c * c for c in normal))
                u = (colour + .5) / len(COAT)
                v = .15 + .7 * ((math.sin(position[0] * 19 + position[1] * 31 + position[2] * 27) + 1) / 2)
                self.vertices.append(dict(position=position, normal=[c / n for c in normal], uv=[u, v],
                                          joints=[index, 0, 0, 0], weights=[1, 0, 0, 0]))
        for k in range(rings - 1):
            for j in range(sides):
                a = start + k * sides + j
                b = start + k * sides + (j + 1) % sides
                self.triangles.extend([[a, b, a + sides], [a + sides, b, b + sides]])

    def segment(self, joint, child, radius, colour, overlap=.03):
        """An ellipsoid along a limb from `joint` to `child`, at rest both on one vertical."""
        top, bottom = self.model(joint), self.model(child)
        centre = [(a + b) / 2 for a, b in zip(top, bottom, strict=True)]
        half = abs(top[1] - bottom[1]) / 2 + overlap
        self.ellipsoid(joint, centre, (radius[0], half, radius[1]), colour)


SHIRT, TROUSERS, BOOTS, SKIN, HAIR = 7, 5, 6, 3, 6


def build():
    r = Rig()
    r.joint("root", None, [0, 0, 0])
    r.joint("pelvis", "root", [0, ANKLE + SHIN + THIGH + .05, 0])
    r.joint("spine", "pelvis", [0, .12, 0])
    r.joint("chest", "spine", [0, .24, 0])
    r.joint("neck", "chest", [0, .22, 0])
    r.joint("head", "neck", [0, .1, 0])
    for side, s in SIDES:
        r.joint(f"arm-{side}/upper", "chest", [0, .17, s * .2])
        r.joint(f"arm-{side}/lower", f"arm-{side}/upper", [0, -.28, 0])
        r.joint(f"arm-{side}/hand", f"arm-{side}/lower", [0, -.25, 0])
    for side, s in SIDES:
        r.joint(f"leg-{side}/thigh", "pelvis", [0, -.05, s * HIP_Z])
        r.joint(f"leg-{side}/shin", f"leg-{side}/thigh", [0, -THIGH, 0])
        r.joint(f"leg-{side}/foot", f"leg-{side}/shin", [0, -SHIN, 0])
    # The body: shapes on single joints, overlapping where they meet.
    pelvis = r.model("pelvis")
    r.ellipsoid("pelvis", [pelvis[0], pelvis[1] - .01, 0], (.12, .1, .17), TROUSERS)
    spine = r.model("spine")
    r.ellipsoid("spine", [spine[0], spine[1] + .1, 0], (.115, .15, .16), SHIRT)
    chest = r.model("chest")
    r.ellipsoid("chest", [chest[0] + .005, chest[1] + .08, 0], (.125, .17, .2), SHIRT)
    neck = r.model("neck")
    r.ellipsoid("neck", [neck[0], neck[1] + .03, 0], (.05, .07, .05), SKIN)
    head = r.model("head")
    r.ellipsoid("head", [head[0] + .015, head[1] + .1, 0], (.1, .12, .09), SKIN, sides=14, rings=10)
    r.ellipsoid("head", [head[0] - .015, head[1] + .15, 0], (.1, .09, .095), HAIR)
    r.ellipsoid("head", [head[0] + .105, head[1] + .085, 0], (.025, .03, .02), SKIN, sides=8, rings=5)
    for side, _ in SIDES:
        r.segment(f"arm-{side}/upper", f"arm-{side}/lower", (.045, .045), SHIRT)
        r.segment(f"arm-{side}/lower", f"arm-{side}/hand", (.037, .037), SKIN)
        hand = r.model(f"arm-{side}/hand")
        r.ellipsoid(f"arm-{side}/hand", [hand[0] + .01, hand[1] - .06, hand[2]], (.03, .07, .035), SKIN)
        r.segment(f"leg-{side}/thigh", f"leg-{side}/shin", (.075, .075), TROUSERS)
        r.segment(f"leg-{side}/shin", f"leg-{side}/foot", (.055, .055), TROUSERS, overlap=.02)
        foot = r.model(f"leg-{side}/foot")
        r.ellipsoid(f"leg-{side}/foot", [foot[0] + .06, foot[1] - .03, foot[2]], (.13, .042, .055), BOOTS)
    return r


def leg_pose(r, pose, pelvis, side, target, toe):
    """Solve one leg to a model-space ankle target, its knee forward, its sole turned by `toe`."""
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


def body_pose(r, feet, ceiling, lean, sway, arms, look=(0, 0), breath=0.0):
    """The pelvis as high as `ceiling` allows with every ankle target in reach and the knees a
    little bent, the torso leaning by `lean`, then each leg solved."""
    hip_y = lambda pelvis_y: pelvis_y - .05
    pelvis_y = ceiling
    for (x, y, z, _), (_, s) in zip(feet, SIDES, strict=True):
        dz = z - (s * HIP_Z + sway)
        horizontal = math.hypot(x, dz)
        most = (THIGH + SHIN) * .985
        pelvis_y = min(pelvis_y, y + math.sqrt(max(0, most * most - horizontal * horizontal)) + .05)
    pose = [j["rest"] for j in r.joints]
    pelvis = [0, pelvis_y, sway]
    pose[r.index["pelvis"]] = [pelvis, IDENT, ONE]
    pose[r.index["spine"]] = [r.joints[r.index["spine"]]["rest"][0], quat(.4 * lean), ONE]
    pose[r.index["chest"]] = [r.joints[r.index["chest"]]["rest"][0], quat(.6 * lean + breath), ONE]
    pose[r.index["neck"]] = [r.joints[r.index["neck"]]["rest"][0], quat(-.55 * lean + look[0] - breath), ONE]
    pose[r.index["head"]] = [r.joints[r.index["head"]]["rest"][0], quat(-.45 * lean + look[1]), ONE]
    for (side, s), (swing, elbow) in zip(SIDES, arms, strict=True):
        upper = r.index[f"arm-{side}/upper"]
        out = axis_quat((1, 0, 0), s * .08)
        pose[upper] = [r.joints[upper]["rest"][0], qmul(out, quat(swing - .4 * lean)), ONE]
        pose[upper + 1] = [r.joints[upper + 1]["rest"][0], quat(elbow), ONE]
    for (side, _), (x, y, z, toe) in zip(SIDES, feet, strict=True):
        leg_pose(r, pose, pelvis, side, [x, y, z], toe)
    return pose


def walk_foot(phase, g):
    """Ahead of the hip, lift and toe of one foot through a walking cycle."""
    stance, step = g["stance"], g["step"]
    if phase < stance:
        return step * (.5 - phase / stance), 0.0, 0.0
    u = (phase - stance) / (1 - stance)
    speed = step / (stance * g["cycle"])
    ahead = step * (-.5 + smooth(u)) - speed * g["cycle"] * (1 - stance) * u * (1 - u) * (1 - 2 * u)
    return ahead, g["lift"] * math.sin(math.pi * u) ** 2, .35 * math.sin(math.tau * u) * math.sin(math.pi * u)


def walk(r, g):
    frames = []
    count = round(KEY_RATE * g["cycle"])
    for k in range(count):
        p = k / count
        feet, arms = [], []
        for (side, s), phase in zip(SIDES, PHASES, strict=True):
            ahead, lift, toe = walk_foot((p + phase) % 1, g)
            feet.append((ahead, ANKLE + lift, s * HIP_Z, toe))
            # Each arm swings with the opposite leg.
            arms.append((-g["arm"] * math.cos(math.tau * (p + phase)) * .9, g["elbow"] + .12 * (1 - math.cos(math.tau * (p + phase)))))
        # Over the stance foot: left (-z) through the first half of the cycle.
        sway = -.022 * math.sin(math.tau * (p + .12))
        frames.append(body_pose(r, feet, g["pelvis"], g["lean"], sway, arms,
                                look=(0, .03 * math.sin(2 * math.tau * p))))
    return frames


def idle(r, cycle, ceiling, lean, arms, spread):
    frames = []
    count = round(KEY_RATE * cycle)
    for k in range(count):
        t = math.tau * k / count
        feet = [(.02, ANKLE, s * (HIP_Z + spread), 0) for _, s in SIDES]
        sway = .012 * math.sin(t)
        frames.append(body_pose(r, feet, ceiling + .006 * math.sin(2 * t), lean, sway,
                                [(a + .03 * math.sin(t), e) for a, e in arms],
                                look=(.02 * math.sin(t + .7), .03 * math.sin(t + 1.3)), breath=.02 * math.sin(2 * t)))
    return frames


def contacts_of(g):
    return {name: [round((1 - phase) % 1, 6), round((1 - phase + g["stance"]) % 1, 6)]
            for name, phase in zip(FOOT_NAMES, PHASES, strict=True)}


def ragdoll():
    """The two-legged fixture's ragdoll rig source (ANIMATION WP12): 17 bodies covering every
    major limb and torso segment with capsules, cuboids and a sphere, 16 limited joints
    (swing-and-twist at spine, neck, head, shoulders, wrists, hips and ankles; hinges about +z
    at elbows and knees) and extra non-colliding pairs."""
    bodies = [
        dict(bone="pelvis", mass_share=0.14, shape=dict(kind="cuboid", half=[0.11, 0.09, 0.16]), offset=[0.0, -0.01, 0.0]),
        dict(bone="spine", mass_share=0.13, shape=dict(kind="cuboid", half=[0.11, 0.12, 0.15]), offset=[0.0, 0.10, 0.0]),
        dict(bone="chest", mass_share=0.17, shape=dict(kind="cuboid", half=[0.12, 0.14, 0.19]), offset=[0.005, 0.08, 0.0]),
        dict(bone="neck", mass_share=0.025, shape=dict(kind="capsule", radius=0.048, half_height=0.025), offset=[0.0, 0.04, 0.0]),
        dict(bone="head", mass_share=0.075, shape=dict(kind="sphere", radius=0.11), offset=[0.005, 0.11, 0.0]),
    ]
    joints = [
        dict(parent="pelvis", child="spine", kind="swing_twist", axis=[0.0, 1.0, 0.0], normal=[1.0, 0.0, 0.0], swing=[0.5, 0.4], twist=[-0.5, 0.5]),
        dict(parent="spine", child="chest", kind="swing_twist", axis=[0.0, 1.0, 0.0], normal=[1.0, 0.0, 0.0], swing=[0.5, 0.4], twist=[-0.5, 0.5]),
        dict(parent="chest", child="neck", kind="swing_twist", axis=[0.0, 1.0, 0.0], normal=[1.0, 0.0, 0.0], swing=[0.6, 0.5], twist=[-0.7, 0.7]),
        dict(parent="neck", child="head", kind="swing_twist", axis=[0.0, 1.0, 0.0], normal=[1.0, 0.0, 0.0], swing=[0.6, 0.5], twist=[-0.8, 0.8]),
    ]
    for side, _ in SIDES:
        bodies.extend([
            dict(bone=f"arm-{side}/upper", mass_share=0.03, shape=dict(kind="capsule", radius=0.045, half_height=0.105), offset=[0.0, -0.14, 0.0]),
            dict(bone=f"arm-{side}/lower", mass_share=0.02, shape=dict(kind="capsule", radius=0.037, half_height=0.095), offset=[0.0, -0.125, 0.0]),
            dict(bone=f"arm-{side}/hand", mass_share=0.01, shape=dict(kind="cuboid", half=[0.03, 0.065, 0.035]), offset=[0.01, -0.06, 0.0]),
            dict(bone=f"leg-{side}/thigh", mass_share=0.10, shape=dict(kind="capsule", radius=0.075, half_height=0.145), offset=[0.0, -0.21, 0.0]),
            dict(bone=f"leg-{side}/shin", mass_share=0.055, shape=dict(kind="capsule", radius=0.055, half_height=0.155), offset=[0.0, -0.205, 0.0]),
            dict(bone=f"leg-{side}/foot", mass_share=0.015, shape=dict(kind="cuboid", half=[0.125, 0.04, 0.052]), offset=[0.06, -0.03, 0.0]),
        ])
        joints.extend([
            dict(parent="chest", child=f"arm-{side}/upper", kind="swing_twist", axis=[0.0, -1.0, 0.0], normal=[1.0, 0.0, 0.0], swing=[1.4, 1.4], twist=[-1.2, 1.2]),
            dict(parent=f"arm-{side}/upper", child=f"arm-{side}/lower", kind="hinge", axis=[0.0, 0.0, 1.0], normal=[0.0, -1.0, 0.0], limits=[-0.05, 2.3]),
            dict(parent=f"arm-{side}/lower", child=f"arm-{side}/hand", kind="swing_twist", axis=[0.0, -1.0, 0.0], normal=[1.0, 0.0, 0.0], swing=[0.8, 0.6], twist=[-0.5, 0.5]),
            dict(parent="pelvis", child=f"leg-{side}/thigh", kind="swing_twist", axis=[0.0, -1.0, 0.0], normal=[1.0, 0.0, 0.0], swing=[1.2, 0.9], twist=[-0.7, 0.7]),
            dict(parent=f"leg-{side}/thigh", child=f"leg-{side}/shin", kind="hinge", axis=[0.0, 0.0, 1.0], normal=[0.0, -1.0, 0.0], limits=[-2.3, 0.05]),
            dict(parent=f"leg-{side}/shin", child=f"leg-{side}/foot", kind="swing_twist", axis=[0.0, -1.0, 0.0], normal=[1.0, 0.0, 0.0], swing=[0.7, 0.4], twist=[-0.4, 0.4]),
        ])
    exclude = [
        ["pelvis", "chest"],
        ["leg-left/thigh", "leg-right/thigh"],
    ]
    return dict(total_mass=72.0, bodies=bodies, joints=joints, exclude=exclude)


def write(assets, folder):
    r = build()
    upright = idle(r, IDLE_CYCLE, .93, -.02, [(.05, .2), (.05, .2)], .01)
    crouched = idle(r, CROUCH_IDLE_CYCLE, .64, -.42, [(.25, .9), (.25, .9)], .05)
    names = [j["name"] for j in r.joints]
    clip = lambda duration, poses: dict(joints=names, duration=duration, poses=poses)
    source = dict(
        clips={"idle": clip(IDLE_CYCLE, upright), "walk": clip(WALK["cycle"], walk(r, WALK)),
               "crouch-idle": clip(CROUCH_IDLE_CYCLE, crouched),
               "crouch-walk": clip(CROUCH["cycle"], walk(r, CROUCH))},
        idle="idle", gaits=[dict(clip="walk")],
        stances=[dict(name="crouched", idle="crouch-idle", gaits=[dict(clip="crouch-walk")])],
        feet=[dict(name=side, chain=[f"leg-{side}/thigh", f"leg-{side}/shin", f"leg-{side}/foot"])
              for side, _ in SIDES],
        bend=[dict(joint=j, share=share, limit=limit) for j, share, limit in BENDS],
        look=[dict(joint=j, share=share, limit=limit) for j, share, limit in LOOK])
    rig = dict(joints=r.joints, vertices=r.vertices, triangles=r.triangles, convention="in_place",
               duration=IDLE_CYCLE, poses=upright)
    (assets / "walker.thanim").write_text(json.dumps(rig, separators=(",", ":"), default=float) + "\n")
    (assets / "walker.thloco").write_text(json.dumps(source, separators=(",", ":"), default=float) + "\n")
    (assets / "walker.thragdoll").write_text(json.dumps(ragdoll(), indent=2, default=float) + "\n")
    authored = dict(stride=dict(walk=WALK["step"] / WALK["stance"], **{"crouch-walk": CROUCH["step"] / CROUCH["stance"]}),
                    contacts={"walk": contacts_of(WALK), "crouch-walk": contacts_of(CROUCH)})
    (folder / "walker-authored.json").write_text(json.dumps(authored, indent=1) + "\n")
