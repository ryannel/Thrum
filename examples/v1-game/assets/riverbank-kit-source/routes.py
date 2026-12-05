#!/usr/bin/env python3
"""Write matched T2 walk routes and held morning/grazing parameters."""

import argparse
import json
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent


def key(tick, eye, target):
    x, y, z = [b - a for a, b in zip(eye, target)]
    return dict(tick=tick, eye=eye, yaw_degrees=math.degrees(math.atan2(x, -z)),
                pitch_degrees=math.degrees(math.atan2(y, math.hypot(x, z))))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    kit = json.loads((HERE / "delivery.json").read_text())
    scene = json.loads((HERE / "audition.json").read_text())
    camera = scene["camera"]
    base = scene["placements"][0]["translation_m"][1]
    keys = [
        key(0, camera["position_m"], camera["target_m"]),
        key(54, [-0.75, base + 1.66, 4.30], [-0.28, base + 0.21, -0.07]),
        key(112, [-0.50, base + 1.66, 3.40], [0.26, base + 0.23, -0.02]),
        key(174, [0.56, base + 1.66, 2.98], [0.98, base + 0.20, -0.14]),
        key(216, [0.56, base + 1.66, 2.98], [0.98, base + 0.20, -0.14]),
    ]
    for name, hour in (("morning", 9.65), ("grazing", 16.90)):
        route = dict(format="thrum-v1-moving-route", version=1,
                     cooked_root=kit["cooked"]["root"], cooked_generation=1, tick_hz=60,
                     phase=[1, 2], origin_tick=180, start={"solar_hours": hour},
                     render_extent=[1280, 720], keys=keys, cuts=[],
                     checkpoints=[dict(tick=n, name=label)
                                  for n, label in ((35, "bank"), (63, "rock"), (174, "deadwood"))],
                     overlay="off")
        params = {"world.paused": True, "sky.solar_time": hour, "camera.yaw": keys[0]["yaw_degrees"],
                  "camera.pitch": keys[0]["pitch_degrees"]}
        held = dict(route, keys=[keys[0], dict(keys[0], tick=6)],
                    checkpoints=[dict(tick=5, name="bank")])
        for extension, value in (("route", route), ("fixed", held), ("params", params)):
            (args.output / f"{name}.{extension}.json").write_text(json.dumps(value, indent=2) + "\n")


if __name__ == "__main__":
    main()
