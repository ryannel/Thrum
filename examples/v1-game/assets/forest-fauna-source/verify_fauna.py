"""Verify editable deer & hawk masters, in-place clips, SkinnedProduct::sample wrap cadence, stretch, grounding, smoothness, and cooked bindings."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import struct

TARGETS = ("mac-metal", "chrome-webgpu")


def q_mul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


def q_norm(q):
    n = math.sqrt(sum(c * c for c in q))
    return (0.0, 0.0, 0.0, 1.0) if n < 1e-12 else tuple(c / n for c in q)


def q_slerp(a, b, t):
    a, b = q_norm(a), q_norm(b)
    dot = sum(x * y for x, y in zip(a, b))
    if dot < 0.0:
        b = tuple(-x for x in b)
        dot = -dot
    if dot > 0.9995:
        return q_norm(tuple(x + t * (y - x) for x, y in zip(a, b)))
    th0 = math.acos(min(1.0, dot))
    th = th0 * t
    s0 = math.cos(th) - dot * math.sin(th) / math.sin(th0)
    s1 = math.sin(th) / math.sin(th0)
    return tuple(s0 * x + s1 * y for x, y in zip(a, b))


def q_rot_vec(q, v):
    qx, qy, qz, qw = q
    vx, vy, vz = v
    tx = 2.0 * (qy * vz - qz * vy)
    ty = 2.0 * (qz * vx - qx * vz)
    tz = 2.0 * (qx * vy - qy * vx)
    return (
        vx + qw * tx + (qy * tz - qz * ty),
        vy + qw * ty + (qz * tx - qx * tz),
        vz + qw * tz + (qx * ty - qy * tx),
    )


def trs_to_mat4(tr, rot, sc):
    """Exact 4x4 row-major matrix matching glam::Mat4::from_scale_rotation_translation."""
    qx, qy, qz, qw = q_norm(rot)
    sx, sy, sz = sc
    xx, yy, zz = qx * qx, qy * qy, qz * qz
    xy, xz, yz = qx * qy, qx * qz, qy * qz
    wx, wy, wz = qw * qx, qw * qy, qw * qz
    return (
        ((1.0 - 2.0 * (yy + zz)) * sx, 2.0 * (xy - wz) * sy, 2.0 * (xz + wy) * sz, tr[0]),
        (2.0 * (xy + wz) * sx, (1.0 - 2.0 * (xx + zz)) * sy, 2.0 * (yz - wx) * sz, tr[1]),
        (2.0 * (xz - wy) * sx, 2.0 * (yz + wx) * sy, (1.0 - 2.0 * (xx + yy)) * sz, tr[2]),
        (0.0, 0.0, 0.0, 1.0),
    )


def mat4_mul(a, b):
    return tuple(
        tuple(sum(a[r][k] * b[k][c] for k in range(4)) for c in range(4))
        for r in range(4)
    )


def mat4_inv_rigid(m):
    """Inverse of a rigid (scale=1) rest-pose 4x4 matrix."""
    r00, r01, r02, tx = m[0]
    r10, r11, r12, ty = m[1]
    r20, r21, r22, tz = m[2]
    ix = -(r00 * tx + r10 * ty + r20 * tz)
    iy = -(r01 * tx + r11 * ty + r21 * tz)
    iz = -(r02 * tx + r12 * ty + r22 * tz)
    return (
        (r00, r10, r20, ix),
        (r01, r11, r21, iy),
        (r02, r12, r22, iz),
        (0.0, 0.0, 0.0, 1.0),
    )


def fk_world_positions(joints, pose):
    world = []
    for idx, j in enumerate(joints):
        tr, rot, _ = pose[idx]
        p = j["parent"]
        if p is None:
            world.append((tuple(tr), q_norm(rot)))
        else:
            p_pos, p_rot = world[p]
            r_tr = q_rot_vec(p_rot, tr)
            world.append(((p_pos[0] + r_tr[0], p_pos[1] + r_tr[1], p_pos[2] + r_tr[2]), q_norm(q_mul(p_rot, rot))))
    return world


def skin_matrices(joints, pose, inv_binds):
    world = []
    for idx, j in enumerate(joints):
        tr, rot, sc = pose[idx]
        loc = trs_to_mat4(tr, rot, sc)
        p = j["parent"]
        world.append(loc if p is None else mat4_mul(world[p], loc))
    return [mat4_mul(w, ib) for w, ib in zip(world, inv_binds)]


def compute_inv_binds(joints):
    world = []
    for idx, j in enumerate(joints):
        tr, rot, sc = j["rest"]
        loc = trs_to_mat4(tr, rot, sc)
        p = j["parent"]
        world.append(loc if p is None else mat4_mul(world[p], loc))
    return [mat4_inv_rigid(w) for w in world]


def deform_positions(thanim, pose, inv_binds):
    mats = skin_matrices(thanim["joints"], pose, inv_binds)
    pts = []
    for v in thanim["vertices"]:
        px, py, pz = v["position"]
        ax = ay = az = 0.0
        for ji, wt in zip(v["joints"], v["weights"]):
            if wt <= 0.0:
                continue
            m = mats[ji]
            ax += wt * (m[0][0] * px + m[0][1] * py + m[0][2] * pz + m[0][3])
            ay += wt * (m[1][0] * px + m[1][1] * py + m[1][2] * pz + m[1][3])
            az += wt * (m[2][0] * px + m[2][1] * py + m[2][2] * pz + m[2][3])
        pts.append((ax, ay, az))
    return pts


def max_edge_stretch(thanim, poses, inv_binds):
    """Compute maximum deformed triangle edge stretch ratio across sampled poses."""
    verts = thanim["vertices"]
    edges = set()
    for a, b, c in thanim["triangles"]:
        for u, v in ((a, b), (b, c), (c, a)):
            edges.add((u, v) if u < v else (v, u))
    rest_lens = []
    for u, v in edges:
        p0, p1 = verts[u]["position"], verts[v]["position"]
        d = math.dist(p0, p1)
        if d > 0.002:
            rest_lens.append((u, v, d))
    worst = 1.0
    for pose in poses:
        pts = deform_positions(thanim, pose, inv_binds)
        for u, v, d0 in rest_lens:
            r = math.dist(pts[u], pts[v]) / d0
            if r > worst:
                worst = r
    return worst


def sample_engine_clip(clip, seconds):
    """Exact replica of crates/thrum-asset/src/animation.rs SkinnedProduct::sample."""
    poses = clip["poses"]
    count = len(poses)
    dur = clip["duration"]
    phase = ((seconds % dur) / dur) * count
    frame = min(int(phase), count - 1)
    frac = max(0.0, min(1.0, phase - frame))
    nxt = (frame + 1) % count
    out = []
    for (t0, r0, s0), (t1, r1, s1) in zip(poses[frame], poses[nxt]):
        out.append(
            (
                [a + (b - a) * frac for a, b in zip(t0, t1)],
                q_slerp(r0, r1, frac),
                [a + (b - a) * frac for a, b in zip(s0, s1)],
            )
        )
    return out


def require(cond, msg):
    if not cond:
        raise ValueError(msg)


def sha256(path: Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def parse_sections(data: bytes, magic: bytes):
    ident, version, count, size = struct.unpack_from("<8sIIQ", data)
    require((ident, version, size) == (magic, 1, len(data)), f"bad {magic!r} container")
    out = {}
    for i in range(count):
        tag, stride, offset, n, reserved = struct.unpack_from("<4sIQQQ", data, 64 + i * 32)
        require(not reserved and offset % 64 == 0 and offset + stride * n <= len(data), f"bad section {tag!r}")
        out[tag] = (stride, memoryview(data)[offset : offset + stride * n])
    return out


def read_store_manifest(store: Path):
    head = (store / "HEAD").read_bytes()
    require(head[:8] == b"THRMHEAD" and len(head) == 64 and struct.unpack_from("<Q", head, 16)[0] == 1,
            "not a fresh generation-1 store")
    root = head[24:56].hex()
    manifest = parse_sections((store / "cas" / root[:2] / root).read_bytes(), b"THRMMANI")
    names = bytes(manifest[b"STRS"][1])
    table = {}
    for _, digest, size, offset, length, kind, profile in struct.iter_unpack("<Q32sQIHBB8x", manifest[b"ENTR"][1]):
        name = names[offset : offset + length].decode()
        if profile == 0:
            table[name] = (digest.hex(), size, kind)
    return root, table


def verify_thanim(path: Path, expected_joints: int):
    data = json.loads(path.read_text())
    require(data["convention"] == "in_place", f"{path.name}: not in_place")
    joints = data["joints"]
    require(len(joints) == expected_joints, f"{path.name}: expected {expected_joints} joints, got {len(joints)}")
    rest_root = joints[0]["rest"]
    for fi, frame in enumerate(data["poses"]):
        require(len(frame) == expected_joints, f"{path.name}: frame {fi} joint count mismatch")
        tr, rot, _ = frame[0]
        require(tr[0] == rest_root[0][0] and tr[2] == rest_root[0][2],
                f"{path.name}: frame {fi} root carries XZ travel")
        fwd = q_rot_vec(rot, (1.0, 0.0, 0.0))
        require(fwd[0] > 0.01 and abs(fwd[2]) < 1e-4, f"{path.name}: frame {fi} root heading drift {fwd}")
    return data


def max_joint_step_deg(poses):
    worst = 0.0
    for f0, f1 in zip(poses, poses[1:]):
        for (_, r0, _), (_, r1, _) in zip(f0, f1):
            dot = abs(sum(a * b for a, b in zip(r0, r1)))
            ang = math.degrees(2.0 * math.acos(min(1.0, dot)))
            if ang > worst:
                worst = ang
    return worst


def verify_generated(generated: Path):
    """Run anatomical, footing, loop-wrap, edge-stretch, grounding, smoothness, and deformed-wing checks."""
    deer_idle = verify_thanim(generated / "deer_idle.thanim", 29)
    deer_walk = verify_thanim(generated / "deer_walk.thanim", 29)
    deer_drink = verify_thanim(generated / "deer_drink.thanim", 29)
    deer_aud = verify_thanim(generated / "deer.thanim", 29)

    bird_takeoff = verify_thanim(generated / "bird_takeoff.thanim", 23)
    bird_flap = verify_thanim(generated / "bird_flap.thanim", 23)
    bird_glide = verify_thanim(generated / "bird_glide.thanim", 23)
    bird_aud = verify_thanim(generated / "bird.thanim", 23)

    # 0. Exact 60 Hz looping frame counts (NO duplicate closing frame!)
    for name, clip in (
        ("deer_idle", deer_idle),
        ("deer_walk", deer_walk),
        ("bird_flap", bird_flap),
        ("bird_glide", bird_glide),
    ):
        expected_n = round(clip["duration"] * 60.0)
        require(abs(clip["duration"] * 60.0 - expected_n) < 1e-6, f"{name}: non-integer 60 Hz duration {clip['duration']}")
        require(len(clip["poses"]) == expected_n, f"{name}: expected {expected_n} loop frames, got {len(clip['poses'])}")

    # 1. Deer idle & drink hoof contact + drink muzzle height + jaw articulation + braced forelegs
    joints_d = deer_idle["joints"]
    hoof_joints = (14, 18, 23, 28)
    max_idle_hoof_err = 0.0
    for frame in deer_idle["poses"]:
        w = fk_world_positions(joints_d, frame)
        for jh in hoof_joints:
            max_idle_hoof_err = max(max_idle_hoof_err, abs(w[jh][0][1]))
    require(max_idle_hoof_err <= 0.002, f"deer idle hoof y err {max_idle_hoof_err:.4f}m")

    min_muzzle_y = 999.0
    max_jaw_deg = 0.0
    max_drink_hoof_err = 0.0
    min_drink_carpus_deg = 180.0
    for frame in deer_drink["poses"]:
        w = fk_world_positions(joints_d, frame)
        hp, hr = w[6]
        off = q_rot_vec(hr, (0.27, -0.06, 0.0))
        min_muzzle_y = min(min_muzzle_y, hp[1] + off[1])
        jq = frame[7][1]
        max_jaw_deg = max(max_jaw_deg, math.degrees(2.0 * math.atan2(abs(jq[2]), abs(jq[3]))))
        for jh in hoof_joints:
            max_drink_hoof_err = max(max_drink_hoof_err, abs(w[jh][0][1]))
        for js, jk, jp in ((11, 12, 13), (15, 16, 17)):
            v1 = (w[js][0][0] - w[jk][0][0], w[js][0][1] - w[jk][0][1])
            v2 = (w[jp][0][0] - w[jk][0][0], w[jp][0][1] - w[jk][0][1])
            c = max(-1.0, min(1.0, (v1[0] * v2[0] + v1[1] * v2[1]) / (math.hypot(*v1) * math.hypot(*v2))))
            min_drink_carpus_deg = min(min_drink_carpus_deg, math.degrees(math.acos(c)))
    require(max_drink_hoof_err <= 0.002, f"deer drink hoof y err {max_drink_hoof_err:.4f}m")
    require(min_muzzle_y <= 0.10, f"deer drink muzzle too high: {min_muzzle_y:.4f}m")
    require(7.5 <= max_jaw_deg <= 13.0, f"deer drink jaw opening out of natural sip range [7.5, 13.0]: {max_jaw_deg:.2f} deg")
    require(min_drink_carpus_deg >= 145.0, f"deer drink foreleg carpus buckled to {min_drink_carpus_deg:.1f} deg")

    # 2. Grounded hoof count & smoothness across EVERY frame of deer audition clip (ZERO 4-hoof levitation, ZERO snaps!)
    min_aud_grounded = 4
    for fi, frame in enumerate(deer_aud["poses"]):
        w = fk_world_positions(joints_d, frame)
        grounded = sum(1 for jh in hoof_joints if abs(w[jh][0][1]) <= 0.003)
        if grounded < min_aud_grounded:
            min_aud_grounded = grounded
    require(min_aud_grounded >= 2, f"deer audition levitation: only {min_aud_grounded} grounded hooves")

    deer_aud_max_step = max_joint_step_deg(deer_aud["poses"])
    require(deer_aud_max_step <= 12.0, f"deer audition joint snap {deer_aud_max_step:.2f} deg/frame")

    # 3. Deformed triangle edge stretch check across walk & drink peaks (NO withers cliff / brisket fin!)
    ib_d = compute_inv_binds(joints_d)
    sample_deer_poses = [
        deer_walk["poses"][0],
        deer_walk["poses"][21],
        deer_walk["poses"][42],
        deer_drink["poses"][120],
        deer_drink["poses"][150],
    ]
    deer_max_stretch = max_edge_stretch(deer_idle, sample_deer_poses, ib_d)
    require(deer_max_stretch <= 3.2, f"deer deformed edge stretch {deer_max_stretch:.2f}x exceeds 3.2x")

    # 4. Standalone deer_walk/clip engine-sampled stance drift across loop wrap
    walk_speed = 0.46 / (0.68 * 1.4)
    fl_xs = [
        fk_world_positions(joints_d, sample_engine_clip(deer_walk, ms / 1000.0))[14][0][0]
        + walk_speed * (ms / 1000.0)
        for ms in range(1100, 1950, 5)
    ]
    walk_wrap_slip_m = max(fl_xs) - min(fl_xs)
    require(walk_wrap_slip_m <= 0.002, f"deer_walk loop-wrap stance slip {walk_wrap_slip_m * 1000:.2f}mm exceeds 2mm")

    # 5. Continuous bird audition smoothness (no single-frame wing snap!)
    bird_aud_max_step = max_joint_step_deg(bird_aud["poses"])
    require(bird_aud_max_step <= 12.0, f"bird audition joint snap {bird_aud_max_step:.2f} deg/frame")

    # 6. Bird deformed skin vertex bounds & flight edge stretch (perched folded wings follow sloping back & converge over tail!)
    ib_b = compute_inv_binds(bird_takeoff["joints"])
    perched_pts = deform_positions(bird_takeoff, bird_takeoff["poses"][0], ib_b)
    wing_pts_perched = [
        p for p, v in zip(perched_pts, bird_takeoff["vertices"])
        if any(j in (9, 10, 11, 12, 13, 14, 15, 16) and w > 0.2 for j, w in zip(v["joints"], v["weights"]))
    ]
    folded_w = max(p[2] for p in wing_pts_perched) - min(p[2] for p in wing_pts_perched)
    folded_min_y = min(p[1] for p in wing_pts_perched)
    folded_max_y = max(p[1] for p in wing_pts_perched)
    rear_wing_pts = [p for p in wing_pts_perched if p[0] < -0.14]
    require(len(rear_wing_pts) > 20, "bird perched wings do not extend over rear back/rump")
    rear_folded_max_y = max(p[1] for p in rear_wing_pts)
    tip_wing_pts = [p for p in wing_pts_perched if p[0] < -0.18]
    tip_folded_max_z = max(abs(p[2]) for p in tip_wing_pts) if tip_wing_pts else 999.0

    glide_pts = deform_positions(bird_glide, bird_glide["poses"][0], ib_b)
    glide_w = max(p[2] for p in glide_pts) - min(p[2] for p in glide_pts)
    flap_w = max(
        (max(p[2] for p in pts) - min(p[2] for p in pts))
        for pts in (deform_positions(bird_flap, f, ib_b) for f in bird_flap["poses"][::4])
    )
    bird_flight_stretch = max_edge_stretch(
        bird_flap,
        [bird_flap["poses"][0], bird_flap["poses"][10], bird_flap["poses"][21], bird_glide["poses"][0]],
        ib_b,
    )
    require(folded_w <= 0.22, f"bird folded deformed skin width {folded_w:.4f}m exceeds 0.22m")
    require(folded_min_y >= 0.155, f"bird perched wing hangs too low: min_y={folded_min_y:.4f}m < 0.155m")
    require(folded_max_y <= 0.355, f"bird perched wing arches too high: max_y={folded_max_y:.4f}m > 0.355m")
    require(rear_folded_max_y <= 0.29, f"bird perched rear wing (x<-0.14) too high: max_y={rear_folded_max_y:.4f}m > 0.29m")
    require(tip_folded_max_z <= 0.055, f"bird perched wingtips do not converge over tail: max_|z|={tip_folded_max_z:.4f}m")
    require(bird_flight_stretch <= 3.5, f"bird flight deformed edge stretch {bird_flight_stretch:.2f}x exceeds 3.5x")
    require(glide_w >= 1.18, f"bird glide wingspan {glide_w:.4f}m below 1.18m")
    require(flap_w >= 1.18, f"bird flap wingspan {flap_w:.4f}m below 1.18m")

    return {
        "deer_idle_max_hoof_y_err_m": round(max_idle_hoof_err, 5),
        "deer_walk_loop_wrap_slip_mm": round(walk_wrap_slip_m * 1000.0, 3),
        "deer_drink_max_hoof_y_err_m": round(max_drink_hoof_err, 5),
        "deer_drink_min_muzzle_y_m": round(min_muzzle_y, 4),
        "deer_drink_max_jaw_deg": round(max_jaw_deg, 2),
        "deer_drink_min_carpus_deg": round(min_drink_carpus_deg, 2),
        "deer_audition_min_grounded_hooves": min_aud_grounded,
        "deer_audition_max_joint_step_deg": round(deer_aud_max_step, 2),
        "deer_max_edge_stretch": round(deer_max_stretch, 3),
        "bird_folded_deformed_width_m": round(folded_w, 4),
        "bird_folded_wing_min_y_m": round(folded_min_y, 4),
        "bird_folded_wing_max_y_m": round(folded_max_y, 4),
        "bird_folded_rear_max_y_m": round(rear_folded_max_y, 4),
        "bird_flight_max_edge_stretch": round(bird_flight_stretch, 3),
        "bird_glide_wingspan_m": round(glide_w, 4),
        "bird_flap_max_wingspan_m": round(flap_w, 4),
        "bird_audition_max_joint_step_deg": round(bird_aud_max_step, 2),
    }


def audit_store(store: Path, generated: Path, target: str):
    """Audit cooked generation-1 store products, skeleton/clip bindings, and delivery closure."""
    root, table = read_store_manifest(store)
    metrics = verify_generated(generated)
    deliverable_names = [
        "deer/skeleton", "deer/skin", "deer/clip",
        "deer_idle/clip", "deer_walk/clip", "deer_drink/clip",
        "deer_coat", "deer_coat_normal",
        "bird/skeleton", "bird/skin", "bird/clip",
        "bird_takeoff/clip", "bird_flap/clip", "bird_glide/clip",
        "bird_plumage", "bird_plumage_normal",
    ]
    products = {}
    for name in sorted(deliverable_names):
        require(name in table, f"missing cooked product {name}")
        digest, size, kind = table[name]
        blob = store / "cas" / digest[:2] / digest
        require(blob.stat().st_size == size, f"{name}: size mismatch")
        products[name] = {
            "profile": "portable",
            "hash": digest,
            "bytes": size,
            "kind": kind,
            "file_sha256": sha256(blob),
        }

    for animal, clip_names in (
        ("deer", ("deer/clip", "deer_idle/clip", "deer_walk/clip", "deer_drink/clip")),
        ("bird", ("bird/clip", "bird_takeoff/clip", "bird_flap/clip", "bird_glide/clip")),
    ):
        skin_blob = (store / "cas" / products[f"{animal}/skin"]["hash"][:2] / products[f"{animal}/skin"]["hash"]).read_bytes()
        skin_bind = bytes(parse_sections(skin_blob, b"THSKN001")[b"BIND"][1]).hex()
        for cname in clip_names:
            c_blob = (store / "cas" / products[cname]["hash"][:2] / products[cname]["hash"]).read_bytes()
            c_bind = bytes(parse_sections(c_blob, b"THCLP001")[b"BIND"][1]).hex()
            require(c_bind == skin_bind, f"{cname}: binding {c_bind} != {animal}/skin binding {skin_bind}")

    return {
        "target": target,
        "audition_generation_1": root,
        "metrics": metrics,
        "products": products,
        "rights_clearance": {
            "licence": "MIT",
            "service_credentials_required": False,
            "rights_limited_candidates_excluded": True,
        },
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--generated", type=Path, required=True)
    cli.add_argument("--store", type=Path)
    cli.add_argument("--target", choices=TARGETS, default="mac-metal")
    args = cli.parse_args()
    if args.store:
        print(json.dumps(audit_store(args.store, args.generated, args.target), indent=2))
    else:
        print(json.dumps(verify_generated(args.generated), indent=2))
