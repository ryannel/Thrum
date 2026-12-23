"""Checks of the herd delivery: the sources Blender wrote, then what the cooker found in them."""
import hashlib
import json
import math
from pathlib import Path
import struct
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "forest-fauna-source"))
from verify_fauna import parse_sections, read_store_manifest  # noqa: E402
from rig import add, qinv, qmul, qrot  # noqa: E402

TARGETS = ("mac-metal", "chrome-webgpu")
DEER_PRODUCTS = ("deer/skeleton", "deer/skin", "deer/clip", "deer/locomotion", "deer-coat",
                 "hind/skeleton", "hind/skin", "hind/clip", "hind-coat")
HAWK_PRODUCTS = ("hawk/skeleton", "hawk/skin", "hawk/clip", "hawk/locomotion", "hawk-coat")
IDLE, TRAVEL, TURN, LOOP, ONCE = range(5)
NO_LOOP = 0xFFFFFFFF


def require(cond, message):
    if not cond:
        raise SystemExit(f"FAIL {message}")


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def text(raw):
    return raw.split(b"\0")[0].decode()


def rows(sections, tag, layout):
    raw = bytes(sections[tag][1]) if tag in sections else b""
    size = struct.calcsize(layout)
    require(len(raw) % size == 0, f"{tag}: odd length")
    return [struct.unpack_from(layout, raw, at) for at in range(0, len(raw), size)]


def globals_of(joints, pose):
    out = []
    for joint, (t, r, _) in zip(joints, pose):
        if joint["parent"] is None:
            out.append((tuple(t), tuple(r)))
        else:
            p, q = out[joint["parent"]]
            out.append((add(p, qrot(q, t)), qmul(q, r)))
    return out


def turn_between(a, b):
    return 2 * math.degrees(math.acos(min(1.0, abs(sum(x * y for x, y in zip(a, b))))))


def pose_gap(a, b):
    """Largest joint turn between two frames, in degrees."""
    return max(turn_between(x[1], y[1]) for x, y in zip(a, b))


def carry(mesh, vertices, inverse, pose):
    world = globals_of(mesh["joints"], pose)
    out = []
    for position, joints, weights in vertices:
        at = [0.0, 0.0, 0.0]
        for j, w in zip(joints, weights):
            if w > 0:
                p, q = inverse[j]
                x = qrot(q, add(position, p))
                k = pose[j][2]
                x = add(world[j][0], qrot(world[j][1], tuple(c * s for c, s in zip(x, k))))
                at = [a + w * c for a, c in zip(at, x)]
        out.append(at)
    return out


def skin_of(mesh, keep=lambda vertex: True):
    rest = globals_of(mesh["joints"], [j["rest"] for j in mesh["joints"]])
    inverse = [(tuple(-c for c in p), qinv(q)) for p, q in rest]
    return [(v["position"], v["joints"], v["weights"]) for v in mesh["vertices"] if keep(v)], inverse


def check_clips(label, mesh, rig, loops):
    """Root convention for every clip, and closure for every loop."""
    names = [j["name"] for j in mesh["joints"]]
    found = {}
    for name, clip in rig["clips"].items():
        require(clip["joints"] == names, f"{label} {name}: joints differ from the skeleton")
        poses = clip["poses"]
        for frame in poses:
            t, r, s = frame[0]
            require(max(abs(t[0]), abs(t[2]), abs(r[0]), abs(r[1]), abs(r[2])) < 1e-6 and s == [1, 1, 1],
                    f"{label} {name}: the root moves")
        step = max(pose_gap(a, b) for a, b in zip(poses, poses[1:]))
        found[name] = dict(frames=len(poses), duration_s=clip["duration"], largest_step_deg=round(step, 2))
        if name in loops:
            wrap = pose_gap(poses[-1], poses[0])
            require(wrap <= step * 1.02 + 0.05, f"{label} {name}: the loop closes with {wrap:.2f} deg against {step:.2f}")
            found[name]["closing_step_deg"] = round(wrap, 2)
    return found


def check_joins(label, rig, joins):
    """Clips that follow one another meet in the same pose."""
    out = {}
    for before, after, most in joins:
        a, b = rig["clips"][before]["poses"], rig["clips"][after]["poses"]
        gap = pose_gap(a[-1], b[0])
        require(gap <= most, f"{label}: {before} ends {gap:.1f} deg from {after}")
        out[f"{before} to {after}"] = round(gap, 2)
    return out


def check_deer(mesh, hind, rig, descriptor, found):
    """Hooves on the ground while they are down, and nothing under it."""
    require([j["name"] for j in hind["joints"]] == [j["name"] for j in mesh["joints"]]
            and [j["rest"] for j in hind["joints"]] == [j["rest"] for j in mesh["joints"]], "the hind's skeleton differs")
    index = {j["name"]: i for i, j in enumerate(mesh["joints"])}
    legs = {f["name"]: f["chain"] for f in rig["feet"]}
    result = dict(sole_error_m=0.0, slip_m=0.0, lowest_skin_m=0.0, least_carpus_deg=180.0, buried_thigh=0.0)
    for foot, chain in legs.items():
        hoof = index[chain[-1]]
        claws = [i for i, j in enumerate(mesh["joints"]) if j["parent"] == hoof]
        sole, inverse = skin_of(mesh, lambda v: v["joints"][v["weights"].index(max(v["weights"]))] in claws)
        low = min(p[1] for p, *_ in sole)
        sole = [v for v in sole if v[0][1] < low + 0.004]
        for name, record in found.items():
            start, end = record["contacts"][foot]
            clip = rig["clips"][name]
            poses = clip["poses"]
            n = len(poses)
            once = record["play"] == ONCE
            down = [k for k in range(n) if (lambda u: start <= u <= end if start <= end else u >= start or u <= end)(k / (n - 1 if once else n))]
            if record["play"] == TRAVEL and foot.startswith("fore"):
                result["least_carpus_deg"] = min(result["least_carpus_deg"], *foreleg_angles(mesh, clip, chain, down))
            speed = record["stride_m"] / record["duration_s"] if record["play"] == TRAVEL else 0.0
            places = []
            for k in down[:: max(1, len(down) // 40)]:
                points = carry(mesh, sole, inverse, poses[k])
                ys = [p[1] for p in points]
                # Bedded, a leg rests on its folded side: its hoof keeps still but stands on nothing.
                if name != "lying":
                    result["sole_error_m"] = max(result["sole_error_m"], abs(min(ys)))
                phase = (k / n - start) % 1 if record["play"] == TRAVEL else 0
                places.append((globals_of(mesh["joints"], poses[k])[hoof][0][0] + speed * phase * record["duration_s"],
                               globals_of(mesh["joints"], poses[k])[hoof][0][2]))
            if places:
                result["slip_m"] = max(result["slip_m"], max(math.dist(a, places[0]) for a in places))
    require(result["sole_error_m"] <= 0.005, f"a planted sole is {result['sole_error_m']:.4f} m off the ground")
    require(result["slip_m"] <= 0.004, f"a planted hoof slips {result['slip_m']:.4f} m")
    # No part of either skin goes under the ground, nor into it when the deer beds.
    for skin in (mesh, hind):
        vertices, inverse = skin_of(skin)
        vertices = vertices[::3]
        for name in ("lie-down", "lying", "get-up", "graze", "walk", "gallop"):
            poses = rig["clips"][name]["poses"]
            for pose in poses[:: max(1, len(poses) // 9)]:
                result["lowest_skin_m"] = min(result["lowest_skin_m"], min(p[1] for p in carry(skin, vertices, inverse, pose)))
    require(result["lowest_skin_m"] >= -0.030, f"the skin sinks {result['lowest_skin_m']:.3f} m into the ground")
    require(result["least_carpus_deg"] >= 165, f"a loaded foreleg bends to {result['least_carpus_deg']:.0f} deg")
    for skin in (mesh, hind):
        for name, at in (("lie-down", 0.75), ("lie-down", 0.9), ("lying", 0.0), ("lying", 0.5), ("get-up", 0.05), ("get-up", 0.15)):
            poses = rig["clips"][name]["poses"]
            result["buried_thigh"] = max(result["buried_thigh"], buried_thigh(skin, poses[int(at * len(poses))]))
    require(result["buried_thigh"] <= 0.002, f"the flank covers {result['buried_thigh']:.1%} of a bedded thigh")
    return {k: round(v, 5) for k, v in result.items()}


def foreleg_angles(mesh, clip, chain, down):
    """The angle at the carpus, shoulder to fetlock, in each frame the hoof is down."""
    index = {j["name"]: i for i, j in enumerate(mesh["joints"])}
    out = []
    for k in down:
        world = globals_of(mesh["joints"], clip["poses"][k])
        a, b, c = (world[index[name]][0] for name in chain[:3])
        u, v = [x - y for x, y in zip(a, b)], [x - y for x, y in zip(c, b)]
        out.append(math.degrees(math.acos(sum(x * y for x, y in zip(u, v)) / math.hypot(*u) / math.hypot(*v))))
    return out


def buried_thigh(mesh, pose):
    """The share of the thighs' outer skin that the flank covers, seen from the side."""
    hind = {i for i, j in enumerate(mesh["joints"]) if j["name"].startswith(("leg_bl", "leg_br"))}
    rows, inverse = skin_of(mesh)
    share = [sum(w for j, w in zip(v[1], v[2]) if j in hind) for v in rows]
    at = carry(mesh, rows, inverse, pose)
    # The outside of the thigh at rest, from the stifle up: its front edge is what a fold can bury.
    outer = [at[i] for i, (v, s) in enumerate(zip(rows, share))
             if s > 0.8 and 0.50 < v[0][1] < 0.72 and v[0][0] > -0.42 and abs(v[0][2]) > 0.12]
    size, cells = 0.03, {}
    for tri in mesh["triangles"]:
        if max(share[i] for i in tri) < 0.35 and -0.45 < rows[tri[0]][0][0] < 0.2:
            p = [at[i] for i in tri]
            for x in range(math.floor(min(q[0] for q in p) / size), math.floor(max(q[0] for q in p) / size) + 1):
                for y in range(math.floor(min(q[1] for q in p) / size), math.floor(max(q[1] for q in p) / size) + 1):
                    cells.setdefault((x, y), []).append(p)
    covered = 0
    for x, y, z in outer:
        for a, b, c in cells.get((math.floor(x / size), math.floor(y / size)), ()):
            d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
            if abs(d) < 1e-9:
                continue
            u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / d
            v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / d
            if u >= 0 and v >= 0 and u + v <= 1:
                over = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2])
                if over * z > 0 and abs(over) > abs(z) + 0.010:
                    covered += 1
                    break
    return covered / len(outer)


def cooked_rig(store, table, name, joints):
    def blob(product):
        digest = table[product][0]
        return (store / "cas" / digest[:2] / digest).read_bytes()

    sections = parse_sections(blob(f"{name}/locomotion"), b"THLOC001")
    binds = {bytes(sections[b"BIND"][1]).hex()}
    skins = [name] + (["herd/hind"] if name == "herd/deer" else [])
    for skin in skins:
        binds.add(bytes(parse_sections(blob(f"{skin}/skin"), b"THSKN001")[b"BIND"][1]).hex())
        binds.add(bytes(parse_sections(blob(f"{skin}/clip"), b"THCLP001")[b"BIND"][1]).hex())
    require(len(binds) == 1, f"{name}: skins, clips and rig bind to different skeletons")
    names = [j["name"] for j in joints]
    _, loops, feet, idle = rows(sections, b"META", "<4I")[0]
    legs = [(text(r[0]), [names[j] for j in r[1:2 + r[5]]]) for r in rows(sections, b"LEGS", "<32s4II")]
    contacts = rows(sections, b"CNTC", "<2f")
    records = rows(sections, b"LOOP", "<32s3I5f")
    links = rows(sections, b"LINK", "<2I") or [(0, NO_LOOP)] * loops
    clips = {}
    for i, r in enumerate(records):
        clips[text(r[0])] = dict(
            play=r[1], duration_s=round(r[4], 5), stride_m=round(r[5], 4), set=links[i][0],
            then=None if links[i][1] == NO_LOOP else text(records[links[i][1]][0]),
            contacts={legs[f][0]: [round(c, 4) for c in contacts[i * feet + f]] for f in range(feet)})
    joint_rows = lambda tag: [names[r[0]] for r in rows(sections, tag, "<I2f")]
    return dict(
        idle=None if idle == NO_LOOP else text(records[idle][0]), clips=clips, legs=dict(legs),
        bend=joint_rows(b"BEND"), look=joint_rows(b"LOOK"),
        stances=[text(r[0]) for r in rows(sections, b"STAN", "<32sI")],
        activities={text(r[0]): text(records[r[1]][0]) for r in rows(sections, b"ACTV", "<32sI")})


def check_rig(label, cooked, descriptor):
    plays = dict(loop=LOOP, once=ONCE)
    for name, want in descriptor["activities"].items():
        require(name in cooked["activities"], f"{label}: no activity {name}")
        got = cooked["clips"][cooked["activities"][name]]
        require(got["play"] == plays[want["play"]] and got["then"] == want.get("then"), f"{label}: {name} plays as {got}")
    require(set(cooked["activities"]) == set(descriptor["activities"]), f"{label}: activities {sorted(cooked['activities'])}")
    require(not cooked["stances"], f"{label}: unexpected stances")
    standing = [n for n, c in cooked["clips"].items() if c["play"] in (IDLE, TRAVEL, TURN)]
    require(sorted(standing) == sorted(descriptor["default_set"]), f"{label}: the default set holds {standing}")
    for name, want in descriptor["clips"].items():
        got = cooked["clips"][name]
        require(abs(got["duration_s"] - want["duration_s"]) < 1e-4, f"{label} {name}: duration {got['duration_s']}")
        if "stride_m" in want:
            require(got["play"] == TRAVEL and abs(got["stride_m"] - want["stride_m"]) <= 0.002,
                    f"{label} {name}: the cooker finds a stride of {got['stride_m']} m, the descriptor says {want['stride_m']}")


def audit(store, target):
    generated = store.parent / "delivery" / "source" / "herd"
    descriptor = json.loads((HERE / "herd.json").read_text())
    root, table = read_store_manifest(store)
    read = lambda name: json.loads((generated / name).read_text())
    deer, hind, hawk = read("deer.thanim"), read("hind.thanim"), read("hawk.thanim")
    deer_rig, hawk_rig = read("deer.thloco"), read("hawk.thloco")
    want = descriptor["deer"]
    cooked = cooked_rig(store, table, "herd/deer", deer["joints"])
    check_rig("deer", cooked, want)
    require(cooked["idle"] == "idle", "the deer's idle")
    require(cooked["legs"] == want["feet"], f"the deer's feet: {cooked['legs']}")
    require([len(c) - 1 for c in cooked["legs"].values()] == [2, 2, 3, 3], "leg segments")
    require(cooked["bend"] == want["bend"] and cooked["look"] == want["look"], "bend or look joints")
    # Every authored contact is listed with its reason, and every other is the cooker's own.
    require({c: sorted(f) for c, f in deer_rig["contacts"].items()} ==
            {c: sorted(o["feet"]) for c, o in want["contact_overrides"].items()}, "contact overrides are not those listed")
    require(all(o["reason"] for o in want["contact_overrides"].values()), "a contact override has no reason")
    require(not hawk_rig.get("contacts") and not descriptor["hawk"]["contact_overrides"], "hawk contact overrides")
    birds = cooked_rig(store, table, "herd/hawk", hawk["joints"])
    check_rig("hawk", birds, descriptor["hawk"])
    require(birds["idle"] is None and not birds["legs"], "the hawk has a ground set")
    loops = lambda rig: {n for n, c in rig["clips"].items() if c["play"] != ONCE}
    result = dict(
        deer=dict(clips=check_clips("deer", deer, deer_rig, loops(cooked)),
                  joins_deg=check_joins("deer", deer_rig, [("idle", "lie-down", 6), ("lie-down", "lying", 4),
                                                           ("lying", "get-up", 4), ("get-up", "idle", 6), ("drink", "idle", 6)]),
                  ground=check_deer(deer, hind, deer_rig, want, cooked["clips"]), cooked=cooked),
        hawk=dict(clips=check_clips("hawk", hawk, hawk_rig, loops(birds)),
                  joins_deg=check_joins("hawk", hawk_rig, [("perched", "take-off", 10), ("land", "perched", 4)]),
                  cooked=birds))
    products = {}
    for name in DEER_PRODUCTS + HAWK_PRODUCTS:
        name = f"herd/{name}"
        require(name in table, f"missing product {name}")
        digest, size, kind = table[name]
        path = store / "cas" / digest[:2] / digest
        require(path.stat().st_size == size, f"{name}: size")
        products[name] = dict(hash=digest, bytes=size, kind=kind, file_sha256=sha256(path))
    require(products["herd/hind/skeleton"]["hash"] == products["herd/deer/skeleton"]["hash"], "the hind has her own skeleton")
    rejected = {c["id"] for c in descriptor["rejected_rights_limited_candidates"]}
    require(descriptor["licence"] == "MIT" and len(rejected) >= 2, "rights record")
    require(all(n.split("/")[0] in ("herd", "glade") for n in table), f"unexpected products {sorted(table)}")
    return dict(target=target, generation_root=root, products=products, findings=result,
                rights=dict(licence="MIT", service_credentials_required=False, excluded=sorted(rejected)))
