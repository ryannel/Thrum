"""Independent second evaluator for the native human rig (ANIMATION WP13).

Reads `examples/clearing/assets/human.thanim` and `examples/clearing/assets/human.thloco`
directly and computes world-space joint positions from first principles using only the Python
standard library. Shares no code with the generator (`human.py`, `generate.py`), `thrum-cook`
or `thrum-animation`.

Writes `examples/clearing/human-samples.json`, which WP13.1's CPU tests compare against the
cooked products and WP13.3's clearing inspection draws as reference points.
"""
import json
import math
from pathlib import Path

ROOT = Path(__file__).parent
THANIM = ROOT / "assets" / "human.thanim"
THLOCO = ROOT / "assets" / "human.thloco"
OUT = ROOT / "human-samples.json"

# Named sample times for each clip: chair-rise (5), walk covering Step 1 start/early/lift/peak/land
# and Step 2 start/lift/peak/land (9), and gaze (5).
SAMPLE_TIMES = {
    "chair-rise": [0.0, 0.4, 0.8, 1.2, 1.6],
    "walk": [0.0, 0.1, 0.2, 0.35, 0.5, 0.8, 1.0, 1.15, 1.3],
    "gaze": [0.0, 0.3, 0.6, 0.9, 1.2],
}


def norm_quat(q):
    x, y, z, w = q
    m = math.sqrt(x * x + y * y + z * z + w * w)
    if m == 0.0:
        return (0.0, 0.0, 0.0, 1.0)
    return (x / m, y / m, z / m, w / m)


def mul_quat(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


def rotate_vec(q, v):
    qx, qy, qz, qw = q
    vx, vy, vz = v
    # v' = v + 2 * cross(q.xyz, cross(q.xyz, v) + qw * v)
    tx = 2.0 * (qy * vz - qz * vy)
    ty = 2.0 * (qz * vx - qx * vz)
    tz = 2.0 * (qx * vy - qy * vx)
    return (
        vx + qw * tx + (qy * tz - qz * ty),
        vy + qw * ty + (qz * tx - qx * tz),
        vz + qw * tz + (qx * ty - qy * tx),
    )


def slerp(a, b, t):
    ax, ay, az, aw = norm_quat(a)
    bx, by, bz, bw = norm_quat(b)
    dot = ax * bx + ay * by + az * bz + aw * bw
    if dot < 0.0:
        bx, by, bz, bw = -bx, -by, -bz, -bw
        dot = -dot
    if dot > 0.9995:
        return norm_quat((
            ax + t * (bx - ax),
            ay + t * (by - ay),
            az + t * (bz - az),
            aw + t * (bw - aw),
        ))
    theta = math.acos(max(-1.0, min(1.0, dot)))
    s0 = math.sin((1.0 - t) * theta) / math.sin(theta)
    s1 = math.sin(t * theta) / math.sin(theta)
    return norm_quat((
        s0 * ax + s1 * bx,
        s0 * ay + s1 * by,
        s0 * az + s1 * bz,
        s0 * aw + s1 * bw,
    ))


def lerp_vec(a, b, t):
    return (
        a[0] + t * (b[0] - a[0]),
        a[1] + t * (b[1] - a[1]),
        a[2] + t * (b[2] - a[2]),
    )


def compose(parent_pos, parent_rot, parent_scale, local):
    t, q, s = local
    scaled = (t[0] * parent_scale[0], t[1] * parent_scale[1], t[2] * parent_scale[2])
    rt = rotate_vec(parent_rot, scaled)
    pos = (parent_pos[0] + rt[0], parent_pos[1] + rt[1], parent_pos[2] + rt[2])
    rot = norm_quat(mul_quat(parent_rot, norm_quat(q)))
    scale = (parent_scale[0] * s[0], parent_scale[1] * s[1], parent_scale[2] * s[2])
    return pos, rot, scale


def forward_kinematics(parents, locals_pose, root_offset=(0.0, 0.0, 0.0)):
    world = []
    for i, parent in enumerate(parents):
        if parent is None:
            pos, rot, scale = compose(root_offset, (0.0, 0.0, 0.0, 1.0), (1.0, 1.0, 1.0), locals_pose[i])
        else:
            pp, pr, ps = world[parent]
            pos, rot, scale = compose(pp, pr, ps, locals_pose[i])
        world.append((pos, rot, scale))
    return [[round(p[0], 6), round(p[1], 6), round(p[2], 6)] for p, _, _ in world]


def sample_clip(poses, duration, time, is_once):
    count = len(poses)
    phase = max(0.0, min(1.0, time / duration)) if is_once else (time / duration) % 1.0
    if is_once:
        at = phase * (count - 1)
        i0 = min(int(math.floor(at)), count - 1)
        i1 = min(i0 + 1, count - 1)
    else:
        at = phase * count
        i0 = int(math.floor(at)) % count
        i1 = (i0 + 1) % count
    frac = at - math.floor(at)
    out = []
    for a, b in zip(poses[i0], poses[i1], strict=True):
        out.append((
            lerp_vec(a[0], b[0], frac),
            slerp(a[1], b[1], frac),
            lerp_vec(a[2], b[2], frac),
        ))
    return out


def derive_walk_stride(parents, clip, foot_indices):
    """Estimate one-cycle stride from planted foot backward sweep along +X."""
    poses = clip["poses"]
    duration = clip["duration"]
    count = len(poses)
    dt = duration / count
    # Compute foot positions across all frames.
    tracks = []
    for frame in poses:
        world = forward_kinematics(parents, frame)
        tracks.append([world[idx] for idx in foot_indices])
    min_y = min(p[1] for frame in tracks for p in frame)
    speeds = []
    for f_idx in range(len(foot_indices)):
        for k in range(count):
            p0 = tracks[k][f_idx]
            p1 = tracks[(k + 1) % count][f_idx]
            if p0[1] <= min_y + 0.005 and p1[1] <= min_y + 0.005:
                vx = (p0[0] - p1[0]) / dt  # backward foot motion = forward body speed
                vy = abs(p1[1] - p0[1]) / dt
                if vx > 0.05 and vy < 0.03:
                    speeds.append(vx)
    speeds.sort()
    median_speed = speeds[len(speeds) // 2]
    return median_speed * duration


def evaluate():
    rig = json.loads(THANIM.read_text())
    loco = json.loads(THLOCO.read_text())

    names = [j["name"] for j in rig["joints"]]
    parents = [j["parent"] for j in rig["joints"]]
    rest = [j["rest"] for j in rig["joints"]]
    pelvis_index = names.index("pelvis")

    foot_indices = [names.index(f["chain"][-1]) for f in loco["feet"]]
    once_clips = {
        a["clip"] for a in loco.get("activities", []) if a.get("play") == "once"
    }

    walk_clip = loco["clips"]["walk"]
    walk_stride = derive_walk_stride(parents, walk_clip, foot_indices)

    bind = forward_kinematics(parents, rest)
    clips_out = {}
    for clip_name, times in SAMPLE_TIMES.items():
        clip = loco["clips"][clip_name]
        is_once = clip_name in once_clips
        entries = []
        for t in times:
            local = sample_clip(clip["poses"], clip["duration"], t, is_once)
            # In-place clips keep root at origin; for the walk, world travel over one cycle
            # equals `walk_stride` along +X (applied once by the world).
            if clip_name == "walk":
                travel_x = walk_stride * (t / clip["duration"])
            else:
                travel_x = 0.0
            world_joints = forward_kinematics(parents, local, root_offset=(travel_x, 0.0, 0.0))
            entries.append(
                dict(
                    time=round(t, 6),
                    world_travel_x=round(travel_x, 6),
                    pelvis_y=world_joints[pelvis_index][1],
                    joints=world_joints,
                )
            )
        clips_out[clip_name] = dict(
            duration=clip["duration"],
            is_once=is_once,
            samples=entries,
        )

    payload = dict(
        joints=names,
        walk_stride=round(walk_stride, 6),
        bind=bind,
        clips=clips_out,
    )
    OUT.write_text(json.dumps(payload, indent=2) + "\n")
    return payload


if __name__ == "__main__":
    result = evaluate()
    print(
        f"wrote {OUT.name}: {len(result['joints'])} joints, "
        f"walk_stride={result['walk_stride']:.4f} m, "
        f"clips={list(result['clips'].keys())}"
    )
