#!/usr/bin/env python3
"""Bind a cooked forest valley and its two routes to a single immutable publication."""

import argparse
import hashlib
import json
import math
import struct
from pathlib import Path

TICK_HZ = 60


def yaw_pitch(view):
    x, y, z = (b-a for a, b in zip(view["position_m"], view["target_m"]))
    return math.degrees(math.atan2(x, -z)), math.degrees(math.atan2(y, math.hypot(x, z)))


def route(keys, name, publication, extent):
    """Short continuous approaches, with a retreat for the bank LOD observation."""
    if name == "open-bank":
        keys = keys[:3] + keys[1::-1]
    elif name == "shoulder-opening":
        keys = [keys[i] for i in (0, 1, 2, 3, 4)]
    result = []
    tick = 0
    speed = 2.1 if name == "open-bank" else 2.2 if name == "shoulder-opening" else 1.8
    for i, key in enumerate(keys):
        if i:
            tick += round(math.dist(key["position_m"], keys[i-1]["position_m"]) * TICK_HZ / speed)
        yaw, pitch = yaw_pitch(key)
        result.append(dict(tick=tick, eye=key["position_m"], yaw_degrees=yaw, pitch_degrees=pitch))
        if i == 0:
            tick += TICK_HZ
            result.append(dict(result[-1], tick=tick))
    result.append(dict(result[-1], tick=tick + TICK_HZ))
    return dict(
        format="thrum-v1-moving-route", version=1, **publication, tick_hz=TICK_HZ,
        phase=[1, 2], origin_tick=2, render_extent=extent, overlay="off",
        start=dict(
            solar_hours=17.36,
            hold_solar=True,
            ambient_occlusion="1.0" if name == "dressed-bend" else "off",
        ),
        cuts=[], keys=result, checkpoints=[
            dict(tick=TICK_HZ, name="approach"),
            dict(tick=result[len(result)//2]["tick"], name="middle"),
            dict(tick=tick, name="overlook"),
        ])


def fixed_view(saved, index):
    """Freeze a saved key rather than authoring a second copy of the camera."""
    pose = saved["keys"][index]
    return dict(saved, cuts=[], keys=[dict(pose, tick=0), dict(pose, tick=120)],
                checkpoints=[dict(tick=60, name="held")])


def write_json(path, value):
    path.write_text(json.dumps(value, separators=(",", ":"), allow_nan=False) + "\n")


def bind(folder, store, extent):
    head = (store / "HEAD").read_bytes()
    if len(head) != 64:
        raise ValueError("Invalid cooked HEAD size")
    epoch, generation, manifest = struct.unpack_from("<IQ32s", head, 12)
    source = json.loads((folder / "valley-source.json").read_text())
    ground = (folder / source["fine_ground"]).read_bytes()
    if hashlib.sha256(ground).hexdigest() != source["ground_sha256"]:
        raise ValueError("Fine ground disagrees with source manifest")
    publication = dict(cooked_root=manifest.hex(), cooked_generation=generation)
    shoulder = source["routes"]["shoulder-opening"]
    views = dict(source["routes"], reveal=shoulder[-2:-1], overlook=shoulder[-1:])
    if "dressed-bend" in source["routes"]:
        bend = source["routes"]["dressed-bend"]
        views.update(riffle=bend[0:1], transition=bend[1:2], pool=bend[2:3], slope=bend[-1:])
    river_meta = folder / "river.json"
    extra = {}
    if river_meta.is_file():
        river = json.loads(river_meta.read_text())
        river_bytes = (folder / river["file"]).read_bytes()
        if hashlib.sha256(river_bytes).hexdigest() != river["sha256"]:
            raise ValueError("Solved river file disagrees with river.json")
        extra["river"] = river
    write_json(folder / "valley.json", dict(source, **extra, **publication, cooked_epoch=epoch, routes=views))
    for name, keys in source["routes"].items():
        write_json(folder / f"{name}.json", route(keys, name, publication, extent))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("store", type=Path)
    parser.add_argument("--extent", type=int, nargs=2, default=[1280, 720])
    parser.add_argument("--fixed-views", type=Path, help="write route-key checkpoint inputs")
    args = parser.parse_args()
    bind(args.folder, args.store, args.extent)
    if args.fixed_views:
        fixed_specs = [
            ("bank", "open-bank", 0),
            ("opening", "shoulder-opening", 0),
            ("reveal", "shoulder-opening", -3),
            ("overlook", "shoulder-opening", -1),
        ]
        if (args.folder / "dressed-bend.json").is_file():
            fixed_specs.extend([
                ("riffle", "dressed-bend", 0),
                ("transition", "dressed-bend", 2),
                ("pool", "dressed-bend", 3),
                ("slope", "dressed-bend", -1),
            ])
        for label, name, key in fixed_specs:
            output = args.fixed_views / label
            output.mkdir(parents=True, exist_ok=True)
            saved = json.loads((args.folder / f"{name}.json").read_text())
            view = label if label in ("reveal", "overlook", "riffle", "transition", "pool", "slope") else name
            write_json(output / f"{view}.json", fixed_view(saved, key))
