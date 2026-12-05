#!/usr/bin/env python3
"""Restore, cook and atomically select the forest bank delivery in local staging."""

import argparse
import hashlib
import json
import math
import random
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
TARGETS = ("mac-metal", "chrome-webgpu")


def read(path):
    return json.loads(path.read_text())


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n")


def identity(path):
    data = path.read_bytes()
    return {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}


class Refused(ValueError):
    """A kit cannot replace the accepted selector."""


def admit(library, selected, candidate, directory):
    if set(candidate) != set(selected):
        raise Refused("candidate does not name the complete input closure")
    paths = {}
    for role, record in candidate.items():
        trusted = selected[role]
        if record["licence"] != "CC0-1.0":
            raise Refused(f"{role}: insufficient redistribution rights")
        if record != trusted:
            raise Refused(f"{role}: not the cleared input for this recipe")
        path = (library / record["path"]).resolve()
        if not path.is_relative_to(library):
            raise Refused(f"{role}: outside the source root")
        try:
            actual = identity(path)
        except FileNotFoundError as error:
            raise Refused(f"{role}: missing dependency") from error
        if actual != record["identity"]:
            raise Refused(f"{role}: substituted bytes (size or SHA-256)")
        # Cook only a staged copy and check it too, not the live library path.
        dest = directory / role
        shutil.copyfile(path, dest)
        if identity(dest) != actual:
            raise Refused(f"{role}: changed during staging")
        paths[role] = dest
    return paths


def vectors(doc, data, accessor, fmt):
    a = doc["accessors"][accessor]
    view = doc["bufferViews"][a["bufferView"]]
    size = struct.calcsize(fmt)
    stride = view.get("byteStride", size)
    offset = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    return [struct.unpack_from(fmt, data, offset + i * stride) for i in range(a["count"])]


def mesh(source, name, positions, normals, uv, indices):
    """Emit the cooker subset of glTF, with only mesh data and one external buffer."""
    data = bytearray()
    accessors = []
    views = []
    for fmt, values, ty, code in (
        ("<3f", positions, "VEC3", 5126), ("<3f", normals, "VEC3", 5126),
        ("<2f", uv, "VEC2", 5126), ("<I", indices, "SCALAR", 5125),
    ):
        begin = len(data)
        for value in values:
            data.extend(struct.pack(fmt, *value))
        views.append({"buffer": 0, "byteOffset": begin, "byteLength": len(data) - begin})
        accessors.append({"bufferView": len(views) - 1, "componentType": code,
                          "count": len(values), "type": ty})
    # Compute accessor bounds from the rounded f32 positions actually stored.
    coordinates = list(zip(*struct.iter_unpack("<3f", data[:views[0]["byteLength"]])))
    accessors[0].update(min=[min(axis) for axis in coordinates], max=[max(axis) for axis in coordinates])
    (source / f"{name}.bin").write_bytes(data)
    write(source / f"{name}.gltf", {
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}], "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "indices": 3,
        }]}],
        "buffers": [{"uri": f"{name}.bin", "byteLength": len(data)}],
        "bufferViews": views, "accessors": accessors,
    })
    return {"min_m": accessors[0]["min"], "max_m": accessors[0]["max"],
            "triangles": len(indices) // 3}


def prop(source, name, doc, data, matrix, seat):
    primitive, = doc["meshes"][0]["primitives"]
    outputs = {}
    for semantic in ("POSITION", "NORMAL"):
        rows = vectors(doc, data, primitive["attributes"][semantic], "<3f")
        outputs[semantic] = [tuple(sum(a * b for a, b in zip(row, point)) for row in matrix)
                             for point in rows]
    positions = outputs["POSITION"]
    # Preserve the baked horizontal pivot for rock-a. The source log is not
    # centred after rotation, so use its footprint centre.
    if name == "bank-deadwood":
        axes = list(zip(*positions))
        cx, cz = [(min(axes[i]) + max(axes[i])) / 2 for i in (0, 2)]
        base = min(axes[1])
    else:
        cx = cz = base = 0.0
    positions = [(x-cx, y-base-seat, z-cz) for x, y, z in positions]
    attributes = primitive["attributes"]
    indices = primitive["indices"]
    fmt = {5123: "<H", 5125: "<I"}[doc["accessors"][indices]["componentType"]]
    return mesh(source, name, positions, outputs["NORMAL"],
                vectors(doc, data, attributes["TEXCOORD_0"], "<2f"),
                vectors(doc, data, indices, fmt))


def floor_height(x, z):
    # A shoulder behind two level placements. The runnel bends out of frame.
    bend = -1.5 + 2.8 * math.sin(0.13 * z)
    distance = abs(x - bend)
    rim = max(0, -z - 4.0) / 5
    bed = -0.9 * math.exp(-(distance / 2.0) ** 2)
    shoulder = 2.4 * (1 - math.exp(-((x - bend) / 5.3) ** 2))
    far_bank = 4.2 * math.exp(-((z + 32) / 12) ** 2)
    texture = 0.14 * math.sin(x * 1.1 + z * 0.6) + 0.1 * math.cos(z * 1.8 - x * 0.7)
    return min(rim, 1) * (bed + shoulder + far_bank) + min(abs(z+1) / 3, 1) * texture * min(
        max(abs(x) - 3.8, -z - 1.8, z - 1.5, 0), 1)


def floor(source, tile_m):
    # Y-up winding and +V towards -Z. The scan repeats at its authored metres.
    x0, z0, step, nx, nz = -28, -44, 0.25, 225, 209
    positions, normals, uv, indices = [], [], [], []
    for j in range(nz):
        z = z0 + j * step
        for i in range(nx):
            x = x0 + i * step
            h = floor_height(x, z)
            dx = (floor_height(x + 0.01, z) - floor_height(x - 0.01, z)) / 0.02
            dz = (floor_height(x, z + 0.01) - floor_height(x, z - 0.01)) / 0.02
            length = math.sqrt(dx*dx + dz*dz + 1)
            positions.append((x, h, z))
            normals.append((-dx/length, 1/length, -dz/length))
            uv.append((x/tile_m, -z/tile_m))
            a = j * nx + i
            if i + 1 < nx and j + 1 < nz:
                indices.extend((v,) for v in (a, a+nx, a+1, a+1, a+nx, a+nx+1))
    return mesh(source, "bank-floor", positions, normals, uv, indices)


def stand_context(source):
    """Trunks and woody roots frame the proof shot. Not part of either prop."""
    rng = random.Random(12)
    positions, normals, uv, indices = [], [], [], []
    locations = [
        (-4.2,-2.8,.43,10.5), (4.8,-2.9,.45,10), (-5.9,-6.1,.34,12),
        (4.15,-7.4,.28,10), (6.2,-9.6,.47,15), (-3.5,-11,.38,16),
        (-6.6,-14,.59,17), (1.45,-11.5,.51,12), (1.1,-15,.37,11),
        (-1.6,-18,.32,10), (8,-16,.53,14), (-9,-17,.45,15),
    ]
    for row in range(3):
        for col in range(12):
            locations.append((-15+2.8*col+rng.uniform(-1.3,1.3),
                              -20-6.1*row+rng.uniform(-2.2,2.2),
                              rng.uniform(.21,.56), rng.uniform(10,18)))
    segments = 14
    for x, z, radius, height in locations:
        origin = len(positions)
        ground = floor_height(x, z)
        phase = rng.uniform(0, math.tau)
        u0, v0 = rng.random(), rng.random()
        lean_x, lean_z = rng.uniform(-.45,.45), rng.uniform(-.32,.32)
        for level, taper in ((-.3, 1.95), (.03, 1.48), (.39, 1.12),
                             (1.25, .92), (.37*height,.78), (.64*height,.55),
                             (.85*height,.30), (height,.045)):
            for side in range(segments+1):
                angle = math.tau*side/segments
                a = angle + phase
                corrugation = 1+.17*math.sin(5*a)+.08*math.cos(3*a+level)
                distance = radius*taper*corrugation
                nx, nz = math.cos(a), math.sin(a)
                px = x + nx*distance + lean_x*max(0,level)/height
                pz = z + nz*distance + lean_z*max(0,level)/height
                y = floor_height(px,pz)+level if level < .1 else ground+level
                positions.append((px, y, pz))
                normals.append((nx, 0, nz))
                uv.append((u0 + radius*angle, v0 + level*.68))
        for ring in range(7):
            for side in range(segments):
                a = origin + ring*(segments+1) + side
                b = a + segments + 1
                indices.extend((v,) for v in (a, b, a+1, a+1, b, b+1))
    return mesh(source, "bank-stand-context", positions, normals, uv, indices)


def author(paths, source, recipe):
    blob = paths["rock_mesh"].read_bytes()
    size, tag = struct.unpack_from("<I4s", blob, 12)
    start = 20 + size
    length, bin_tag = struct.unpack_from("<I4s", blob, start)
    if blob[:4] != b"glTF" or tag != b"JSON" or bin_tag != b"BIN\0":
        raise Refused("unexpected rock source container")
    rock = json.loads(blob[20:start])
    wood = read(paths["deadwood_mesh"])
    matrix = read(paths["deadwood_rest"])["rotationRows"]
    stats = {
        "floor": floor(source, recipe["floor_tile_m"]),
        "audition_stand": stand_context(source),
        "rock": prop(source, "bank-rock", rock, blob[start+8:start+8+length],
                     ((1, 0, 0), (0, 1, 0), (0, 0, 1)), recipe["rock_seating_m"]),
        "deadwood": prop(source, "bank-deadwood", wood, paths["deadwood_buffer"].read_bytes(),
                         matrix, recipe["deadwood_seating_m"]),
    }
    for role in ("floor", "rock", "deadwood"):
        for channel in ("colour", "normal"):
            suffix = ".linear" if channel == "normal" else ""
            original = paths[f"{role}_{channel}"]
            name = f"{role}-{channel}{suffix}"
            if role == "floor":
                shutil.copyfile(original, source / f"{name}.jpg")
            else:
                subprocess.run(["ffmpeg", "-v", "error", "-f", "image2", "-c:v", "mjpeg",
                                "-i", original, "-vf", "scale=1024:1024:flags=area",
                                "-frames:v", "1", "-threads", "1", "-pix_fmt", "rgb24",
                                source / f"{name}.png"], check=True)
    return stats


def closure(directory):
    return {p.relative_to(directory).as_posix(): identity(p)
            for p in sorted(directory.rglob("*")) if p.is_file()}


def cooked(store):
    head = (store / "HEAD").read_bytes()
    if len(head) != 64 or head[:8] != b"THRMHEAD" or struct.unpack_from("<Q", head, 16)[0] != 1:
        raise Refused("not a clean generation-1 publication")
    root = head[24:56].hex()
    products = closure(store / "cas")
    if f"{root[:2]}/{root}" not in products:
        raise Refused("cooked manifest missing")
    return {"generation": 1, "root": root, "cas": products}


def publish(library, staging, cooker, candidate=None, *, trial=False):
    recipe = read(HERE / "kit.json")
    selected = recipe["inputs"]
    staging.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".candidate-", dir=staging) as temp:
        workspace = Path(temp)
        inputs = workspace / "inputs"
        delivery = workspace / "delivery"
        source = delivery / "source"
        store = delivery / "store"
        inputs.mkdir()
        source.mkdir(parents=True)
        paths = admit(library, selected, selected if candidate is None else candidate, inputs)
        stats = author(paths, source, recipe)
        result = subprocess.run([cooker, "cook", source, store], capture_output=True, text=True)
        if result.returncode or "generation 1" not in result.stdout or not (store / "HEAD").exists():
            raise Refused(f"cooker did not publish the kit: {result.stdout}{result.stderr}")
        products = cooked(store)
        record = {"source": closure(source), "cooked": products, "geometry": stats}
        if trial:
            delivery.rename(staging / "audition-candidate")
            return record
        if record != read(HERE / "delivery.json"):
            raise Refused("staged source or cooked products differ from the selected exact delivery")
        root = products["root"]
        deliveries = staging / "deliveries"
        deliveries.mkdir(exist_ok=True)
        destination = deliveries / root
        if destination.exists():
            if closure(destination / "source") != record["source"] or cooked(destination / "store") != products:
                raise Refused("existing accepted delivery is not usable")
        else:
            delivery.rename(destination)
        # One atomic pointer selects both hosts. Never edit a known-good store in place.
        selector = workspace / "accepted.json"
        write(selector, {target: {"root": root, "generation": 1, "profile_policy": "device",
                                  "store": f"deliveries/{root}/store"} for target in TARGETS})
        selector.replace(staging / "accepted.json")
        return read(staging / "accepted.json")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library", type=Path, required=True)
    parser.add_argument("--staging", type=Path, required=True)
    parser.add_argument("--cooker", type=Path, default=Path("target/release/thrum-cook"))
    parser.add_argument("--candidate-inputs", type=Path)
    parser.add_argument("--trial", action="store_true", help="retain a candidate for audition, without switching either pin")
    args = parser.parse_args()
    try:
        result = publish(args.library.resolve(), args.staging.resolve(), args.cooker.resolve(),
                         read(args.candidate_inputs) if args.candidate_inputs else None, trial=args.trial)
    except Refused as error:
        parser.exit(1, f"Refused: {error}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
