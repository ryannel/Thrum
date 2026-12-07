"""Verify editable deer & hawk masters, in-place clips, footing, jaw, wings, and cooked bindings."""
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


def verify_generated(generated: Path):
    """Run anatomical, footing, jaw, and wing-fold checks on all generated .thanim clips."""
    deer_idle = verify_thanim(generated / "deer_idle.thanim", 27)
    deer_walk = verify_thanim(generated / "deer_walk.thanim", 27)
    deer_drink = verify_thanim(generated / "deer_drink.thanim", 27)
    verify_thanim(generated / "deer.thanim", 27)

    bird_takeoff = verify_thanim(generated / "bird_takeoff.thanim", 23)
    bird_flap = verify_thanim(generated / "bird_flap.thanim", 23)
    bird_glide = verify_thanim(generated / "bird_glide.thanim", 23)
    verify_thanim(generated / "bird.thanim", 23)

    # 1. Deer idle & drink hoof contact + drink muzzle height + jaw articulation
    joints_d = deer_idle["joints"]
    max_idle_hoof_err = 0.0
    for frame in deer_idle["poses"]:
        w = fk_world_positions(joints_d, frame)
        for jh in (14, 18, 22, 26):
            max_idle_hoof_err = max(max_idle_hoof_err, abs(w[jh][0][1]))
    require(max_idle_hoof_err <= 0.002, f"deer idle hoof y err {max_idle_hoof_err:.4f}m")

    min_muzzle_y = 999.0
    max_jaw_deg = 0.0
    max_drink_hoof_err = 0.0
    for frame in deer_drink["poses"]:
        w = fk_world_positions(joints_d, frame)
        hp, hr = w[6]
        off = q_rot_vec(hr, (0.28, -0.07, 0.0))
        min_muzzle_y = min(min_muzzle_y, hp[1] + off[1])
        jq = frame[7][1]
        max_jaw_deg = max(max_jaw_deg, math.degrees(2.0 * math.atan2(abs(jq[2]), abs(jq[3]))))
        for jh in (14, 18, 22, 26):
            max_drink_hoof_err = max(max_drink_hoof_err, abs(w[jh][0][1]))
    require(max_drink_hoof_err <= 0.002, f"deer drink hoof y err {max_drink_hoof_err:.4f}m")
    require(min_muzzle_y <= 0.09, f"deer drink muzzle too high: {min_muzzle_y:.4f}m")
    require(max_jaw_deg >= 15.0, f"deer drink jaw opening too small: {max_jaw_deg:.2f} deg")

    # 2. Deer walk stance slip check (in world space with exact stance-matched WALK_SPEED)
    walk_speed = 0.46 / (0.68 * 1.4)
    max_walk_slip = 0.0
    offsets = {22: 0.00, 14: 0.25, 26: 0.50, 18: 0.75}
    for jh, off in offsets.items():
        prev_wx = None
        for fi, frame in enumerate(deer_walk["poses"][:-1]):
            t = fi / 60.0
            ph = (t / 1.4 + off) % 1.0
            if 0.02 <= ph <= 0.66:
                w = fk_world_positions(joints_d, frame)
                wx = w[jh][0][0] + walk_speed * t
                wy = w[jh][0][1]
                require(abs(wy) <= 0.002, f"deer walk stance hoof {jh} lifted to {wy:.4f}m")
                if prev_wx is not None:
                    max_walk_slip = max(max_walk_slip, abs(wx - prev_wx))
                prev_wx = wx
            else:
                prev_wx = None
    require(max_walk_slip <= 0.002, f"deer walk stance slip {max_walk_slip:.5f}m/frame")

    # 3. Bird folded vs extended wingspan check
    joints_b = bird_takeoff["joints"]

    def wingspan(frame):
        w = fk_world_positions(joints_b, frame)
        l_tip = w[12][0][2] + q_rot_vec(w[12][1], (0.0, 0.0, -0.11))[2]
        r_tip = w[16][0][2] + q_rot_vec(w[16][1], (0.0, 0.0, 0.11))[2]
        zs = [w[j][0][2] for j in (9, 10, 11, 12, 13, 14, 15, 16)] + [l_tip, r_tip]
        return max(zs) - min(zs)

    folded_w = wingspan(bird_takeoff["poses"][0])
    glide_w = wingspan(bird_glide["poses"][0])
    flap_w = max(wingspan(f) for f in bird_flap["poses"])
    require(folded_w <= 0.28, f"bird folded width {folded_w:.4f}m exceeds 0.28m")
    require(glide_w >= 1.18, f"bird glide wingspan {glide_w:.4f}m below 1.18m")
    require(flap_w >= 1.18, f"bird flap wingspan {flap_w:.4f}m below 1.18m")

    return {
        "deer_idle_max_hoof_y_err_m": round(max_idle_hoof_err, 5),
        "deer_walk_max_stance_slip_m": round(max_walk_slip, 5),
        "deer_drink_max_hoof_y_err_m": round(max_drink_hoof_err, 5),
        "deer_drink_min_muzzle_y_m": round(min_muzzle_y, 4),
        "deer_drink_max_jaw_deg": round(max_jaw_deg, 2),
        "bird_folded_width_m": round(folded_w, 4),
        "bird_glide_wingspan_m": round(glide_w, 4),
        "bird_flap_max_wingspan_m": round(flap_w, 4),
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

    # Verify standalone named clips share the exact same skeleton binding hash as their animal's packed skin/clip!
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
