"""Regenerate the original Thrum clearing, its in-place, four-beat fixture and its two-legged fixture."""
import json
import math
from pathlib import Path
import struct
import zlib

ROOT = Path(__file__).parent / "assets"
COAT = [
    (135, 85, 49), (172, 113, 66), (195, 141, 91), (221, 175, 125),
    (225, 202, 161), (87, 67, 55), (44, 37, 34), (149, 95, 78),
]
J = []
V = []
T = []
IDENT = [0, 0, 0, 1]
ONE = [1, 1, 1]


def joint(name, parent, offset):
    J.append(dict(name=name, parent=parent, rest=[offset, IDENT, ONE]))


def vertex(position, normal, coat, joint_index, next_index=None, blend=0):
    # A row gives a small amount of variation without crossing adjacent palette swatches.
    u = (coat + .5) / len(COAT)
    v = .15 + .7 * ((math.sin(position[0] * 19 + position[1] * 31 + position[2] * 27) + 1) / 2)
    n = math.sqrt(sum(x * x for x in normal))
    V.append(dict(position=position, normal=[i / n for i in normal], uv=[u, v],
                  joints=[joint_index, next_index or 0, 0, 0], weights=[1-blend, blend, 0, 0]))


def connect(start, rings, sides):
    for k in range(rings - 1):
        for j in range(sides):
            a = start + k * sides + j
            b = start + k * sides + (j + 1) % sides
            T.extend([[a, a+sides, b], [a+sides, b+sides, b]])


def spine_weight(x):
    """Share of a torso vertex carried by the spine, so the front half bends into a turn."""
    return smooth((x + .15) / .35)


def shape(centre, radii, joint_index, colours, tilt=0, sides=14, rings=9):
    """Ellipsoid in the animal's longitudinal plane. A torso shape blends body to spine."""
    start = len(V)
    c, s = math.cos(tilt), math.sin(tilt)
    for k in range(rings):
        theta = .001 + k / (rings - 1) * (math.pi - .002)
        for j in range(sides):
            phi = 2 * math.pi * j / sides
            x, y, z = math.cos(theta), math.sin(theta)*math.cos(phi), math.sin(theta)*math.sin(phi)
            a, b, d = (x*radii[0], y*radii[1], z*radii[2])
            na, nb, nd = (x/radii[0], y/radii[1], z/radii[2])
            position = (centre[0]+a*c-b*s, centre[1]+a*s+b*c, centre[2]+d)
            if joint_index == BODY:
                vertex(position, (na*c-nb*s, na*s+nb*c, nd), colours(x, y, z), BODY, SPINE,
                       spine_weight(position[0]))
            else:
                vertex(position, (na*c-nb*s, na*s+nb*c, nd), colours(x, y, z), joint_index)
    connect(start, rings, sides)


def leg(x, y, z, upper, lower, hoof, front, parent):
    start, sides = len(V), 10
    for depth, rx, rz, bend in [
        (-.24, .035, .032, 0), (-.13, .073, .051, 0), (-.045, .117 if front else .145, .082, 0),
        (.065, .077 if front else .115, .063, 0), (.17, .059, .048, .05),
        (.27, .046, .039, .32), (.365, .042, .035, .68),
        (.42, .036, .029, .93), (.54, .026, .024, 1),
        (.64, .024, .023, 1), (.679, .026, .024, 1),
        (.695, .035, .031, 1), (.729, .046, .037, 1), (.762, .036, .031, 1),
        (.762, .0001, .0001, 1),
    ]:
        for i in range(sides):
            a = i * 2 * math.pi / sides
            color = 6 if depth > .69 else 5 if depth > .46 else (2 if math.cos(a) >= .2 else 1)
            toe = max(0, depth - .679) * .46
            position = (x+toe+rx*math.cos(a), y-depth, z+rz*math.sin(a))
            normal = (math.cos(a), 0.0, math.sin(a))
            if depth <= .065:
                shoulder = max(0, min(1, (depth+.18)/.245))
                vertex(position, normal, color, parent, upper, shoulder)
            elif depth <= .64:
                vertex(position, normal, color, upper, lower, bend)
            else:
                # The pastern blends into the ankle. The sole has its own
                # joint, so shin articulation cannot tip the bearing surface.
                blend = min(1, (depth-.64)/(.695-.64))
                vertex(position, normal, color, lower, hoof, blend)
    first_triangle = len(T)
    connect(start, (len(V)-start)//sides, sides)
    for tri in T[first_triangle:]:
        tri[1], tri[2] = tri[2], tri[1]


def quat(a):
    return [0, 0, math.sin(a/2), math.cos(a/2)]


def axis_quat(axis, a):
    s = math.sin(a/2)
    return [axis[0]*s, axis[1]*s, axis[2]*s, math.cos(a/2)]


def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return [aw*bx + ax*bw + ay*bz - az*by, aw*by - ax*bz + ay*bw + az*bx,
            aw*bz + ax*by - ay*bx + az*bw, aw*bw - ax*bx - ay*by - az*bz]


def qinv(q):
    return [-q[0], -q[1], -q[2], q[3]]


def qrot(q, v):
    x, y, z, _ = qmul(qmul(q, [v[0], v[1], v[2], 0]), qinv(q))
    return [x, y, z]


BODY, SPINE, NECK, HEAD = 1, 2, 3, 4


# Timeline shared with src/gait.rs. The packed clip runs at 80 authored keys/s.
KEY_RATE = 80
CYCLE, STANCE, STEP = 1.2, .66, .35
SPEED = STEP / (STANCE * CYCLE)
WALK_TIME, TRANSITION, RAMP = 10.4, 1.6, .6
OFFSETS = (0, .43)
TRANSITION_BASE = 2.5
SLOT = 1.75


def solve(dx, dy, upper, lower, knee_sign):
    reach = math.hypot(dx, dy)
    a = math.atan2(dx, -dy) + knee_sign * math.acos(
        max(-1, min(1, (upper*upper + reach*reach - lower*lower)/(2*upper*reach))))
    b = math.atan2(dx-upper*math.sin(a), -(dy+upper*math.cos(a)))
    return a, b - a


def smooth(u):
    u = min(1, max(0, u))
    return u*u*(3-2*u)


def ramp_distance(seconds):
    u = min(1, seconds/RAMP)
    return SPEED * (RAMP * u**3 * (1-.5*u) + max(0, seconds-RAMP))


def route(seconds):
    braking = max(0, seconds-(WALK_TIME-RAMP))
    return ramp_distance(seconds) - SPEED*braking + ramp_distance(RAMP) - ramp_distance(RAMP-braking)


def swing(u):
    lift = math.sin(math.pi*u)**2
    return .115*lift, .25*math.sin(math.tau*u)*lift


def walk_foot(phase):
    if phase < STANCE:
        return STEP * (.5 - phase/STANCE), 0, 0
    u = (phase-STANCE)/(1-STANCE)
    # Match the stance derivative across contact, with soft lift and drop.
    return STEP * (-.5+smooth(u)) - SPEED*CYCLE*(1-STANCE)*u*(1-u)*(1-2*u), *swing(u)


def transfer(seconds, phase, arrival):
    """World foot track relative to the hip's rest X. Change anchors in swing only."""
    first = WALK_TIME - TRANSITION if arrival else 0
    last = first + TRANSITION
    swing_time = (1-STANCE)*CYCLE
    # Give a clipped boundary step at least 260 ms. A fragment shorter
    # than 100 ms belongs to the neighbouring stride instead.
    if arrival:
        release = (math.floor((last-.10)/CYCLE+phase-STANCE)+STANCE-phase)*CYCLE
        lift_at, land_at = min(release, last-.26), min(last, release+swing_time)
        old, new = SPEED*(release-RAMP/2) - STEP/2, route(WALK_TIME)
    else:
        touch = (math.ceil((first+.10)/CYCLE+phase)-phase)*CYCLE
        lift_at, land_at = max(first, touch-swing_time), max(first+.26, touch)
        old, new = 0, SPEED*(touch-RAMP/2) + STEP/2
    if seconds <= lift_at and not arrival:
        return old, 0, 0
    if seconds >= land_at and arrival:
        return new, 0, 0
    if lift_at < seconds < land_at:
        u = (seconds-lift_at)/(land_at-lift_at)
        return old + (new-old)*smooth(u), *swing(u)
    stride, lift, toe = walk_foot((seconds/CYCLE+phase) % 1)
    return SPEED*(seconds-RAMP/2) + stride, lift, toe


def stride_pose(feet, p, targets, weight=1):
    t = math.tau*p
    bob = weight * (.027 * math.cos(2*t) - .056)
    pitch = weight * (.045 * math.sin(t) + .018 * math.sin(2*t))
    rock = weight * .024 * math.sin(2*t)
    c, s = math.cos(pitch), math.sin(pitch)
    pose = [j["rest"] for j in J]
    # Lower the torso only if a planted anchor would otherwise be out of
    # reach. Resolve all four before solving any leg, so they share the hip shift.
    body_y = .92+bob
    legs = []
    for (upper, lower, hoof, l1, l2, _, knee), (stride, lift, toe) in zip(feet, targets, strict=True):
        x, y, _ = J[upper]["rest"][0]
        dx = x+stride - (rock+c*x-s*y)
        sole_y = .070+lift-s*x-c*y
        reach = l1+l2-.001*weight
        assert abs(dx) < reach
        body_y = min(body_y, sole_y + math.sqrt(reach**2-dx**2))
        legs.append((upper, lower, hoof, l1, l2, knee, dx, sole_y, toe))
    pose[1] = [[rock,body_y,0], quat(pitch), ONE]
    pose[NECK] = [J[NECK]["rest"][0], quat(weight*(.073*math.cos(2*t+.45) - .48*pitch)), ONE]
    pose[HEAD] = [J[HEAD]["rest"][0], quat(weight*(-.083*math.cos(2*t+.25) - .34*pitch)), ONE]
    for upper, lower, hoof, l1, l2, knee, dx, sole_y, toe in legs:
        dy = sole_y-body_y
        a, b = solve(c*dx+s*dy, -s*dx+c*dy, l1, l2, knee)
        pose[upper] = [J[upper]["rest"][0], quat(a), ONE]
        pose[lower] = [J[lower]["rest"][0], quat(b), ONE]
        pose[hoof] = [J[hoof]["rest"][0], quat(toe - pitch - a - b), ONE]
    return pose


def transition_pose(feet, seconds, offset, arrival):
    weight = smooth((WALK_TIME-seconds if arrival else seconds)/RAMP)
    if weight == 0:
        return [j["rest"] for j in J]
    p = (seconds+offset)/CYCLE
    targets = []
    for _, _, _, _, _, phase, _ in feet:
        x, lift, toe = transfer(seconds, phase+offset/CYCLE, arrival)
        targets.append((x-route(seconds), lift, toe))
    return stride_pose(feet, p, targets, weight)


def animal():
    joint("root", None, [0, 0, 0])
    joint("body", 0, [0, .92, 0])
    joint("spine", BODY, [0, 0, 0])
    joint("neck", SPINE, [.38, .08, 0])
    joint("head", NECK, [.24, .38, 0])
    shape((-.04, .98, 0), (.62, .225, .213), 1,
          lambda x,y,z: 0 if y>.50 else 4 if y<-.63 else 1 if x<.3 else 2, tilt=-.03)
    shape((.37, .98, 0), (.23, .217, .192), 1,
          lambda x,y,z: 0 if y>.57 else 4 if y<-.63 else 1, tilt=.12)
    shape((-.47, 1.035, 0), (.27, .21, .202), 1, lambda x,y,z: 4 if x<-.55 else 1, tilt=.23)
    shape((-.689, 1.025, 0), (.145, .052, .065), 1, lambda x,y,z: 4 if y<0 else 0, tilt=.66)
    shape((.53, 1.19, 0), (.34, .135, .133), NECK,
          lambda x,y,z: 4 if y<-.1 else 1 if y>.5 else 2, tilt=1.03)
    shape((.664, 1.415, 0), (.185, .112, .100), HEAD,
          lambda x,y,z: 0 if y>.5 else 4 if y<-.35 else 1, tilt=-.12)
    shape((.827, 1.359, 0), (.128, .06, .070), HEAD, lambda x,y,z: 6 if x>.72 else 3, tilt=-.33)
    for sign in (-1, 1):
        shape((.638, 1.532, sign*.093), (.15, .043, .048), HEAD,
              lambda x,y,z: 7 if sign*z<-.24 else 1, tilt=2.03)
        shape((.702, 1.444, sign*.092), (.033, .018, .013), HEAD, lambda *_: 6, sides=8, rings=5)
        shape((.708, 1.45, sign*.104), (.008, .006, .003), HEAD, lambda *_: 4, sides=6, rings=5)
    feet = []
    for front, x, phase, knee in [(True, .40, .25, -1), (False, -.45, 0.0, 1)]:
        for side, side_phase in [(-1, .5), (1, 0)]:
            z = side*.154
            upper, lower, hoof = len(J), len(J)+1, len(J)+2
            L1 = .345 if front else .375
            L2 = .692 - L1
            parent = SPINE if front else BODY
            joint(f"{'front' if front else 'hind'}-{side}/upper", parent, [x, -.158, z])
            joint(f"{'front' if front else 'hind'}-{side}/lower", upper, [0,-L1,0])
            joint(f"{'front' if front else 'hind'}-{side}/hoof", lower, [0,-L2,0])
            leg(x, .762, z, upper, lower, hoof, front, parent)
            feet.append((upper, lower, hoof, L1, L2, phase+side_phase, knee))
    FEET[:] = feet
    poses = []
    for i in range(round(KEY_RATE*CYCLE)):
        p = i/(KEY_RATE*CYCLE)
        poses.append(stride_pose(feet, p, [walk_foot((p+leg[5]) % 1) for leg in feet]))
    # Explicit closure at key 96 lets the game replay the 1.2 s walk range.
    # Keys 100 through 188 form the second loop: a listening head and neck
    # while the bearing feet stay in the rest pose. Its start at 1.25 s
    # lands on the far sampler's 12 Hz grid, so it cannot replay a walk key.
    poses.append(poses[0])
    poses.extend([[j["rest"] for j in J]]*3)
    for i in range(89):
        t = math.tau*i/88
        pose = [j["rest"] for j in J]
        pose[NECK] = [J[NECK]["rest"][0], quat(.047*math.sin(t)), ONE]
        pose[HEAD] = [J[HEAD]["rest"][0], quat(.028*math.sin(t+.62) + .022*math.sin(2*t)), ONE]
        poses.append(pose)
    poses.extend([poses[-1]]*3)
    for i, offset in enumerate(OFFSETS):
        for arrival in (False, True):
            key = round(KEY_RATE*(TRANSITION_BASE + SLOT*(2*i + arrival)))
            poses.extend([poses[-1]]*(key-len(poses)))
            for sample in range(round(KEY_RATE*TRANSITION)+1):
                seconds = (WALK_TIME-TRANSITION if arrival else 0) + sample/KEY_RATE
                poses.append(transition_pose(feet, seconds, offset, arrival))
    duration = math.ceil(len(poses)/KEY_RATE*4)/4
    poses.extend([poses[-1]]*(round(KEY_RATE*duration)-len(poses)))
    return dict(joints=J, vertices=V, triangles=T, convention="in_place", duration=duration, poses=poses)


FEET = []
# The trot lands diagonal pairs together: fore-left with hind-right, then fore-right with hind-left.
TROT_CYCLE, TROT_STANCE, TROT_STEP, TROT_LIFT = .62, .42, .33, .14
TROT_PHASES = (0, .5, .5, 0)
# A turn on the spot steps each foot round the root, four-beat, one way per loop.
TURN_CYCLE, TURN_STANCE, TURN_ANGLE, TURN_LIFT = 1.0, .7, .8, .09
WALK_PHASES = (.75, .25, .5, 0)
FOOT_NAMES = ("fore-left", "fore-right", "hind-left", "hind-right")
BENDS = (("spine", .45, .30), ("neck", .35, .35), ("head", .2, .25))
# The look chain: the neck carries a little under half of a turn towards a look target.
LOOK = (("neck", .45, .7), ("head", .55, .8))


def leg_solve(pose, body, body_rot, leg_index, target, hoof_yaw, toe, offset=None):
    """Solve one leg to a root-frame hoof target with hip roll, knee bend and a flat sole."""
    upper, lower, hoof, l1, l2, _, knee = FEET[leg_index]
    offset = offset or J[upper]["rest"][0]
    hip = [b + o for b, o in zip(body, qrot(body_rot, offset), strict=True)]
    d = qrot(qinv(body_rot), [t - h for t, h in zip(target, hip, strict=True)])
    # A planar leg stays in its signed bend plane. Pitch can carry the target
    # above the local horizontal, where atan2(0, negative) rolls it by pi.
    if d[1] > 0:
        roll, reach = math.atan2(d[2], d[1]), -math.hypot(d[1], d[2])
    else:
        roll, reach = -math.atan2(d[2], -d[1]), math.hypot(d[1], d[2])
    a, b = solve(d[0], -reach, l1, l2, knee)
    upper_rot = qmul(axis_quat((1, 0, 0), roll), quat(a))
    lower_rot = quat(b)
    pose[upper] = [offset, upper_rot, ONE]
    pose[lower] = [J[lower]["rest"][0], lower_rot, ONE]
    above = qmul(qmul(body_rot, upper_rot), lower_rot)
    sole = qmul(axis_quat((0, 1, 0), hoof_yaw), quat(toe))
    pose[hoof] = [J[hoof]["rest"][0], qmul(qinv(above), sole), ONE]


def hip_reach(body, body_rot, leg_index, target):
    upper, _, _, l1, l2, _, _ = FEET[leg_index]
    hip = [b + o for b, o in zip(body, qrot(body_rot, J[upper]["rest"][0]), strict=True)]
    return math.dist(hip, target), l1 + l2 - .002


def body_pose(targets, body_y, pitch, rock, neck, head):
    """Lower the body until every hoof target is in reach, then solve the legs."""
    body_rot = quat(pitch)
    for _ in range(60):
        body = [rock, body_y, 0]
        if all(hip_reach(body, body_rot, i, t[0])[0] <= hip_reach(body, body_rot, i, t[0])[1]
               for i, t in enumerate(targets)):
            break
        body_y -= .002
    pose = [j["rest"] for j in J]
    pose[BODY] = [[rock, body_y, 0], body_rot, ONE]
    pose[NECK] = [J[NECK]["rest"][0], quat(neck), ONE]
    pose[HEAD] = [J[HEAD]["rest"][0], quat(head), ONE]
    for i, (target, yaw, toe) in enumerate(targets):
        leg_solve(pose, [rock, body_y, 0], body_rot, i, target, yaw, toe)
    return pose


def hoof_rest(i):
    upper = FEET[i][0]
    x, _, z = J[upper]["rest"][0]
    return x, z


def trot_foot(phase):
    """Distance ahead of the hip, lift and toe roll through a trot cycle."""
    if phase < TROT_STANCE:
        return TROT_STEP * (.5 - phase/TROT_STANCE), 0, 0
    u = (phase-TROT_STANCE)/(1-TROT_STANCE)
    speed = TROT_STEP/(TROT_STANCE*TROT_CYCLE)
    lift = TROT_LIFT*math.sin(math.pi*u)**2
    return (TROT_STEP * (-.5+smooth(u)) - speed*TROT_CYCLE*(1-TROT_STANCE)*u*(1-u)*(1-2*u),
            lift, .3*math.sin(math.tau*u)*math.sin(math.pi*u)**2)


def trot():
    frames = []
    count = round(KEY_RATE*TROT_CYCLE)
    for k in range(count):
        p = k/count
        targets = []
        for i, phase in enumerate(TROT_PHASES):
            x, z = hoof_rest(i)
            ahead, lift, toe = trot_foot((p+phase) % 1)
            targets.append(([x+ahead, .070+lift, z], 0, toe))
        # Lowest at mid-stance of each diagonal pair, highest in the suspension between.
        t = math.tau*(p - TROT_STANCE/2)
        frames.append(body_pose(targets, .90 + .028*math.cos(2*t), -.02*math.sin(2*t), 0,
                                -.05 + .04*math.cos(2*t+.5), .03 - .035*math.cos(2*t+.3)))
    return frames


def turn(side):
    frames = []
    sweep = TURN_ANGLE*TURN_STANCE
    count = round(KEY_RATE*TURN_CYCLE)
    for k in range(count):
        p = k/count
        targets = []
        for i, phase in enumerate(WALK_PHASES):
            x, z = hoof_rest(i)
            u = (p+phase) % 1
            if u < TURN_STANCE:
                yaw, lift = side*sweep*(.5 - u/TURN_STANCE), 0
            else:
                w = (u-TURN_STANCE)/(1-TURN_STANCE)
                yaw, lift = side*sweep*(-.5 + smooth(w)), TURN_LIFT*math.sin(math.pi*w)**2
            c, s_ = math.cos(yaw), math.sin(yaw)
            targets.append(([x*c + z*s_, .070+lift, -x*s_ + z*c], yaw, 0))
        t = math.tau*p
        frames.append(body_pose(targets, .905 + .01*math.cos(4*t), 0, 0,
                                .03*math.sin(t), side*.02 + .02*math.sin(2*t)))
    return frames


# Activities (ANIMATION WP8). Every hoof stays where it stands through each of them: the body
# is set by its fore and hind hips' heights over hooves that do not move, so the legs fold under
# it and unfold in one motion.
HIP_SPAN = .85
STAND_HIP = .762
LIE_HIP = .15
# Fore shoulder setback at rest. Keep the two links folded beside the hoof
# with room for the knee and the thickness of the shin above the ground.
LIE_SHIFT = -.012
# Drinking: the body pitched forward over bent forelegs, the neck down and the head turned to
# put the muzzle at the water 0.69 m ahead of the root.
DRINK = dict(front=.403, hind=.75, neck=-1.55, head=.75)
DRINK_START, DRINKING, LIE_DOWN, LYING, GET_UP = 1.3, 2.0, 2.6, 3.0, 2.2


def hip_pose(front, hind, neck, head, shift=None):
    """Pitch over standing hooves. A shoulder shift asks for the bedding pose."""
    # The longer upper hind segment needs more clearance at full flexion.
    if shift is not None:
        hind += .065 * (1 - ease(hind, LIE_HIP, .5))
    pitch = math.asin((front - hind) / HIP_SPAN)
    body_y = hind + .45 * math.sin(pitch) + .158 * math.cos(pitch)
    body, body_rot = [0, body_y, 0], quat(pitch)
    if shift is not None:
        body[0] = -.075 * (1 - ease(hind, .24, .58))
    pose = [j["rest"] for j in J]
    pose[BODY] = [body, body_rot, ONE]
    pose[NECK] = [J[NECK]["rest"][0], quat(neck), ONE]
    pose[HEAD] = [J[HEAD]["rest"][0], quat(head), ONE]
    for i in range(4):
        x, z = hoof_rest(i)
        offset = J[FEET[i][0]]["rest"][0]
        if shift is not None:
            # As the torso rocks back, protract the shoulders and tuck the
            # haunches. Measure from the standing hoof in the root frame so
            # pitching the chest cannot drive a knee through the floor.
            # Allow the trailing hind hoof a half-step behind standing.
            move = shift if i < 2 else -STEP / 2
            weight = 1 - ease(front if i < 2 else hind, .24, .57)
            px, py, pz = qrot(body_rot, offset)
            offset = qrot(qinv(body_rot), [blend(px, x + move - body[0], weight), py, pz])
        leg_solve(pose, body, body_rot, i, [x, .070, z], 0, 0, offset)
    return pose


def ease(u, a, b):
    """0 before `a`, 1 after `b`, smooth between."""
    return smooth((u - a) / (b - a))


def blend(a, b, w):
    return a + (b - a) * w


def once_frames(seconds, at):
    """A clip played once: its first frame its start and its last its end."""
    n = round(KEY_RATE * seconds)
    return [at(k / n) for k in range(n + 1)]


def loop_frames(seconds, at):
    n = round(KEY_RATE * seconds)
    return [at(k / n) for k in range(n)]


def drink_start():
    def at(u):
        w, lead = smooth(u), ease(u, 0, .75)
        return hip_pose(blend(STAND_HIP, DRINK["front"], w), blend(STAND_HIP, DRINK["hind"], w),
                        blend(0, DRINK["neck"], lead), blend(0, DRINK["head"], lead))
    return once_frames(DRINK_START, at)


def drinking():
    def at(u):
        t = math.tau * u
        sip = math.sin(2 * t)
        return hip_pose(DRINK["front"] + .004 * math.sin(t), DRINK["hind"],
                        DRINK["neck"] + .025 * sip, DRINK["head"] - .05 * sip + .02 * math.sin(t))
    return loop_frames(DRINKING, at)


def lie_down():
    # The fore end kneels first, then the hind end folds and the body settles on its legs.
    def at(u):
        front = blend(blend(STAND_HIP, .30, ease(u, 0, .42)), LIE_HIP, ease(u, .42, .86))
        hind = blend(STAND_HIP, LIE_HIP, ease(u, .3, .86))
        dip = math.sin(math.pi * ease(u, 0, .8))
        return hip_pose(front, hind, -.35 * dip, .25 * dip - .1 * ease(u, .7, 1),
                        LIE_SHIFT * ease(u, .4, .86))
    return once_frames(LIE_DOWN, at)


def lying():
    def at(u):
        t = math.tau * u
        return hip_pose(LIE_HIP + .003 * math.sin(t), LIE_HIP + .003 * math.sin(t),
                        .03 * math.sin(t + .4), -.1 + .02 * math.sin(2 * t), LIE_SHIFT)
    return loop_frames(LYING, at)


def get_up():
    # The hind end rises first, the head thrown forward for balance, then the fore end.
    def at(u):
        hind = blend(blend(LIE_HIP, .45, ease(u, 0, .42)), STAND_HIP, ease(u, .42, .8))
        front = blend(LIE_HIP, STAND_HIP, ease(u, .3, .92))
        dip = math.sin(math.pi * ease(u, .05, 1))
        return hip_pose(front, hind, -.4 * dip, -.1 * (1 - ease(u, .6, 1)) + .2 * dip,
                        LIE_SHIFT * (1 - ease(u, .25, .8)))
    return once_frames(GET_UP, at)


def contacts_of(phases, stance):
    return {name: [round((1-phase) % 1, 6), round((1-phase+stance) % 1, 6)]
            for name, phase in zip(FOOT_NAMES, phases, strict=True)}


def locomotion(walk, idle):
    names = [j["name"] for j in J]
    clip = lambda duration, poses: dict(joints=names, duration=duration, poses=poses)
    feet = [dict(name=name, chain=[J[i]["name"] for i in leg[:3]]) for name, leg in zip(FOOT_NAMES, FEET, strict=True)]
    source = dict(
        clips=dict(idle=clip(IDLE_CYCLE, idle), walk=clip(CYCLE, walk), trot=clip(TROT_CYCLE, trot()),
                   **{"turn-left": clip(TURN_CYCLE, turn(1)), "turn-right": clip(TURN_CYCLE, turn(-1)),
                      "drink-start": clip(DRINK_START, drink_start()), "drinking": clip(DRINKING, drinking()),
                      "lie-down": clip(LIE_DOWN, lie_down()), "lying": clip(LYING, lying()),
                      "get-up": clip(GET_UP, get_up())}),
        idle="idle", gaits=[dict(clip="walk"), dict(clip="trot")], turns=["turn-left", "turn-right"],
        activities=[dict(name="drink", clip="drink-start", play="once", then="drinking"),
                    dict(name="lie-down", clip="lie-down", play="once", then="lying"),
                    dict(name="get-up", clip="get-up", play="once")],
        feet=feet, bend=[dict(joint=j, share=share, limit=limit) for j, share, limit in BENDS],
        look=[dict(joint=j, share=share, limit=limit) for j, share, limit in LOOK])
    authored = dict(
        stride=dict(walk=STEP/STANCE, trot=TROT_STEP/TROT_STANCE),
        turn_angle={"turn-left": TURN_ANGLE, "turn-right": TURN_ANGLE},
        turn_side={"turn-left": 1, "turn-right": -1},
        contacts=dict(walk=contacts_of(WALK_PHASES, STANCE), trot=contacts_of(TROT_PHASES, TROT_STANCE),
                      **{name: contacts_of(WALK_PHASES, TURN_STANCE) for name in ("turn-left", "turn-right")}))
    return source, authored


IDLE_CYCLE = 1.1


def png(path, width, height, rgb):
    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name+data))
    raw = b"".join(b"\0" + bytes(component for x in range(width) for component in rgb(x,y)) for y in range(height))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width,height,8,2,0,0,0))
                     + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def gltf(name, positions, indices, uv_scale=None):
    stride = struct.pack("<" + "f"*3*len(positions), *(v for row in positions for v in row))
    index_data = struct.pack("<"+"I"*len(indices), *indices)
    vertex_uv = b"" if uv_scale is None else b"".join(struct.pack("<ff", x*uv_scale, z*uv_scale) for x,_,z in positions)
    (ROOT/f"{name}.bin").write_bytes(stride + index_data + vertex_uv)
    doc = dict(asset=dict(version="2.0"), scene=0, scenes=[dict(nodes=[0])], nodes=[dict(mesh=0)],
               meshes=[dict(primitives=[dict(attributes=dict(POSITION=0),indices=1)])],
               buffers=[dict(uri=f"{name}.bin",byteLength=len(stride)+len(index_data)+len(vertex_uv))],
               bufferViews=[dict(buffer=0,byteLength=len(stride),target=34962),
                            dict(buffer=0,byteOffset=len(stride),byteLength=len(index_data),target=34963)],
               accessors=[dict(bufferView=0,componentType=5126,count=len(positions),type="VEC3",
                               min=[min(c) for c in zip(*positions)],max=[max(c) for c in zip(*positions)]),
                          dict(bufferView=1,componentType=5125,count=len(indices),type="SCALAR")])
    if uv_scale is not None:
        doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"] = 2
        doc["bufferViews"].append(dict(buffer=0,byteOffset=len(stride)+len(index_data),byteLength=len(vertex_uv),target=34962))
        doc["accessors"].append(dict(bufferView=2,componentType=5126,count=len(positions),type="VEC2"))
    (ROOT/f"{name}.gltf").write_text(json.dumps(doc,separators=(",",":"))+"\n")


def landscape():
    # The upper clearing is interrupted by the pool opening, with separate four bank strips.
    positions, indices = [], []
    def quad(x, z, X, Z, level):
        start = len(positions)
        positions.extend([(x,level,z),(x,level,Z),(X,level,Z),(X,level,z)])
        indices.extend(start+i for i in (0,1,2,0,2,3))
    quad(-75, -75, 75, -3.1, 0.0)
    quad(-75, -.8, 75, 75, 0.0)
    quad(-75, -3.1, 8.9, -.8, 0.0)
    quad(15.1, -3.1, 75, -.8, 0.0)
    gltf("floor",positions,indices,.38)
    # The upper bank has an open ledge. Its solid riser is behind the hooves,
    # leaving the sightline from the water to the passing animal clear.
    gltf("bank", [(-4,0,-4.75),(4,0,-4.75),(-4,2.95,-4.65),(4,2.95,-4.65),
                  (-4,3,-4.01),(4,3,-4.01),(-4,3,-7),(4,3,-7),(-4,0,-8),(4,0,-8)],
         [0,1,2,2,1,3,4,5,6,6,5,7,6,7,8,8,7,9,0,2,6,0,6,8,1,9,7,1,7,3])
    # Tapered layered pine silhouette. Each layer has its own shoulder and overhang.
    positions, indices = [], []
    for y,r in [(0,.12),(1.2,.09),(1.0,1.05),(1.26,.94),(2.3,.24),(2.07,.75),
                (2.34,.66),(3.22,.15),(3.0,.48),(3.19,.41),(4.1,.017)]:
        start=len(positions)
        for j in range(8):
            a=2*math.pi*j/8
            radius=r*(.92+.08*math.cos(j*2.7+y))
            positions.append((radius*math.cos(a),y,radius*math.sin(a)))
        if start:
            for j in range(8):
                a=start+j
                b=start+(j+1)%8
                indices.extend([a-8,a,b-8,a,b,b-8])
    gltf("pine",positions,indices)

    positions, indices = [], []
    for i in range(13):
        a = i * 2.39996323
        c, s = math.cos(a), math.sin(a)
        r = .14 + .12*math.sin(1.7*i)
        h = .32 + .27*(.5+.5*math.sin(i*3.1))
        start = len(positions)
        positions.extend([(r*c-.025*s,0,r*s+.025*c), (r*c+.025*s,0,r*s-.025*c),
                          (.34*c,h*.62,.34*s), (.53*c,h,.53*s)])
        indices.extend([start+j for j in (0,1,2,1,0,2,0,2,3,2,0,3)])
    gltf("tuft",positions,indices)


# The ground course south of the clearing (ANIMATION WP2): a grid with x varying fastest, its
# column at the step doubled so the riser is upright. `src/ground.rs` reads the same triangles
# from `course.bin` as SIM-3D fixed collision. Along +x: a slope up, a side slope across, a step
# no higher than the move's step height, a bank down to its foot and uneven ground at the foot.
# Heights stand LIFT above the floor.
COURSE_ORIGIN = (-8.0, 10.0)
COURSE_CELL = .1
COURSE_SIZE = (181, 81)
LIFT = .004
PLATEAU = .7
RISER = (2.0, .12)
BANK = (3.2, 4.8)


def clamp01(u):
    return max(0.0, min(1.0, u))


def course_height(x, z, upper):
    ramp = lambda a, b: clamp01((x-a)/(b-a))
    foot = .035 + .03*math.sin(2.3*x+.7*z)*math.cos(1.7*z-.9*x) + .015*math.sin(5.1*x+3.3*z)
    side = ramp(-1.5, -.7) * (1 - ramp(.2, 1.0)) * .22 * max(-2.0, min(2.0, z-14.0))
    top = PLATEAU + side + (RISER[1] if upper else 0.0)
    if x < -1.5:
        h = PLATEAU * ramp(-4.5, -1.5)
    elif x < BANK[0]:
        h = top
    else:
        h = top + (foot - top) * ramp(*BANK)
    edge = smooth(clamp01((z-10.0)/1.0)) * smooth(clamp01((18.0-z)/1.0)) * smooth(clamp01((10.0-x)/1.0))
    return LIFT + max(0.0, h) * edge


def course():
    (w, d), (x0, z0) = COURSE_SIZE, COURSE_ORIGIN
    columns = []
    for i in range(w):
        x = round(x0 + i*COURSE_CELL, 4)
        if abs(x - RISER[0]) < 1e-6:
            columns.append((x, False))
        columns.append((x, x >= RISER[0] - 1e-6))
    positions = []
    for j in range(d):
        z = round(z0 + j*COURSE_CELL, 4)
        positions.extend((x, course_height(x, z, upper), z) for x, upper in columns)
    w = len(columns)
    indices = []
    for j in range(d-1):
        for i in range(w-1):
            a = j*w + i
            indices.extend([a, a+w, a+w+1, a, a+w+1, a+1])
    gltf("course", positions, indices, .38)


# The shore beside the pool (ANIMATION WP8): a slope rising north towards the bank, east of the
# water, where an animal lies down. `src/ground.rs` reads its triangles from `shore.bin` too.
SHORE_ORIGIN = (15.0, -3.2)
SHORE_CELL = .1
SHORE_SIZE = (41, 51)
SHORE_RISE = (1.6, -1.4, .5)


def shore_height(x, z):
    ramp = clamp01((SHORE_RISE[0] - z) / (SHORE_RISE[0] - SHORE_RISE[1]))
    edge = smooth(clamp01((x - 15.2) / .5)) * smooth(clamp01((18.8 - x) / .5))
    return LIFT + SHORE_RISE[2] * ramp * edge


def shore():
    (w, d), (x0, z0) = SHORE_SIZE, SHORE_ORIGIN
    positions = [(round(x0 + i*SHORE_CELL, 4), 0.0, round(z0 + j*SHORE_CELL, 4)) for j in range(d) for i in range(w)]
    positions = [(x, shore_height(x, z), z) for x, _, z in positions]
    indices = []
    for j in range(d-1):
        for i in range(w-1):
            a = j*w + i
            indices.extend([a, a+w, a+w+1, a, a+w+1, a+1])
    gltf("shore", positions, indices, .38)


def soil(x, y):
    a,b = x*math.tau/128, y*math.tau/128
    coarse = math.sin(2*a+3*b) + math.cos(5*a-b)*.5 + math.sin(a-3*b)*.6
    grain = ((x*11521 ^ y*39563 ^ (x+1)*(y+1)*19373) % 31 - 15) * .44
    return tuple(round(c+2.7*coarse+grain) for c in (114,111,71))


if __name__ == "__main__":
    ROOT.mkdir(exist_ok=True)
    rig = animal()
    (ROOT/"roe.thanim").write_text(json.dumps(rig, separators=(",", ":"), default=float)+"\n")
    walk_keys = round(KEY_RATE*CYCLE)
    idle_start = walk_keys + 4
    source, authored = locomotion(rig["poses"][:walk_keys], rig["poses"][idle_start:idle_start+88])
    (ROOT/"roe.thloco").write_text(json.dumps(source, separators=(",", ":"), default=float)+"\n")
    (Path(__file__).parent/"roe-authored.json").write_text(json.dumps(authored, indent=1)+"\n")
    import walker
    walker.write(ROOT, Path(__file__).parent)
    import human
    human.write(ROOT, Path(__file__).parent)
    import eval_native_rig
    eval_native_rig.evaluate()
    import head
    head.write()
    import eval_head
    eval_head.evaluate()
    png(ROOT/"coat.png",64,32,lambda x,y: tuple(max(0,min(255,c + round(1.6*math.sin(y*.97+x*.19)))) for c in COAT[x//8]))
    png(ROOT/"white.png",4,4,lambda *_:(240,240,240))
    png(ROOT/"soil.png",128,128,soil)
    landscape()
    course()
    shore()
