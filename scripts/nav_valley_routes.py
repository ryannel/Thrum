#!/usr/bin/env python3
"""Write the navigation selection's capture routes (NAVIGATION WP2.1 and WP2.2) for a bound forest valley.

Each route holds one camera pose over the walk from the ridge to the riverbank, in the moving-route format the
forest captures read, pinned to the binding's cooked publication. `nav-above` and `nav-walking-height` are fixed
views (with `nav-above-low` and the `nav-gate-close` close-up of the fallen log), captured with THRUM_NAVIGATION_FROM=1500 (after the gate closed and the path was redrawn round it), since a
fixed forest take holds its first frames. The realtime take of the walk comes in two parts under the route frame
cap: `nav-walk-start` from the ridge past the gate's closing, and `nav-walk-finish`, captured with
THRUM_NAVIGATION_FROM=1200, on to the riverbank. A route's first eye
must be its approach's camera, so OUTPUT/binding is the binding again, its packets linked, with a valley.json that
adds the views as approaches; capture with THRUM_FOREST_BINDING=OUTPUT/binding.
"""

import argparse
import json
import math
import struct
from pathlib import Path

TICK_HZ = 60
# The walker stands 120 ticks on the ridge, walks about 2,224 ticks and then stands at the bank.
HELD = 1500  # THRUM_NAVIGATION_FROM for the stills: the gate has closed and the path has been redrawn round it
FINISH = 1200  # THRUM_NAVIGATION_FROM for the walk's second part, which overlaps the first
START_END = 1320  # the first part's ticks: set-off at 120, the gate closes near 886
FINISH_END = 120 + 2300 - FINISH  # the second part's ticks, to a moment after arrival


def ground_height(folder, x, z):
    data = (folder / "ground.bin").read_bytes()
    _, width, depth = struct.unpack_from("<Iii", data, 0)
    cell, ox, _, oz = struct.unpack_from("<ffff", data, 12)
    fx, fz = (x - ox) / cell, (z - oz) / cell
    ix, iz = int(math.floor(fx)), int(math.floor(fz))
    u, v = fx - ix, fz - iz
    h = lambda i, j: struct.unpack_from("<f", data, 28 + 4 * (j * width + i))[0]
    # Cells split (00, 01, 11) and (00, 11, 10), with digits local (x, z).
    if v >= u:
        return h(ix, iz) + u * (h(ix + 1, iz + 1) - h(ix, iz + 1)) + v * (h(ix, iz + 1) - h(ix, iz))
    return h(ix, iz) + u * (h(ix + 1, iz) - h(ix, iz)) + v * (h(ix + 1, iz + 1) - h(ix + 1, iz))


def pose(eye, target):
    x, y, z = (b - a for a, b in zip(eye, target))
    return math.degrees(math.atan2(x, -z)), math.degrees(math.atan2(y, math.hypot(x, z)))


def route(publication, eye, target, end, checkpoint, extent):
    yaw, pitch = pose(eye, target)
    key = dict(eye=list(eye), yaw_degrees=yaw, pitch_degrees=pitch)
    return dict(format="thrum-v1-moving-route", version=1, **publication, tick_hz=TICK_HZ, phase=[1, 2],
                origin_tick=2, render_extent=extent, overlay="off",
                start=dict(solar_hours=15.5, hold_solar=True, ambient_occlusion="off"),
                cuts=[], keys=[dict(key, tick=0), dict(key, tick=end)],
                checkpoints=[dict(tick=checkpoint, name="held")])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binding", type=Path, help="bound forest valley folder")
    parser.add_argument("output", type=Path)
    parser.add_argument("--extent", type=int, nargs=2, default=[1280, 720])
    args = parser.parse_args()
    saved = json.loads((args.binding / "open-bank.json").read_text())
    publication = dict(cooked_root=saved["cooked_root"], cooked_generation=saved["cooked_generation"])
    walk_eye = (6.0, ground_height(args.binding, 6.0, 14.0) + 1.7, 14.0)
    views = {
        "nav-above": ((13.0, 62.0, 30.0), (12.0, 10.0, 4.0), 60, 20),
        "nav-above-low": ((13.0, 40.0, 22.0), (12.0, 12.0, 4.0), 60, 20),
        "nav-walking-height": (walk_eye, (24.0, ground_height(args.binding, 24.0, 8.0) + 0.5, 8.0), 60, 20),
        "nav-gate-close": ((13.0, ground_height(args.binding, 13.0, 9.0) + 5.0, 9.0),
                           (7.5, ground_height(args.binding, 7.5, 2.0), 2.0), 60, 20),
        "nav-walk-start": ((22.0, 40.0, 50.0), (11.0, 10.0, 4.0), START_END, START_END // 2),
        "nav-walk-finish": ((22.0, 40.0, 50.0), (11.0, 10.0, 4.0), FINISH_END, FINISH_END // 2),
    }
    binding = args.output / "binding"
    binding.mkdir(parents=True, exist_ok=True)
    for packet in ("ground.bin", "surface.bin", "river.bin"):
        source, link = (args.binding / packet).resolve(), binding / packet
        if source.is_file() and not link.exists():
            link.symlink_to(source)
    valley = json.loads((args.binding / "valley.json").read_text())
    for name, (eye, target, _, _) in views.items():
        valley["routes"][name] = [dict(position_m=list(eye), target_m=list(target))]
    (binding / "valley.json").write_text(json.dumps(valley, separators=(",", ":")) + "\n")
    for name, (eye, target, end, checkpoint) in views.items():
        # The browser names the approach after the route file.
        path = args.output / f"{name}.json"
        path.write_text(json.dumps(route(publication, eye, target, end, checkpoint, args.extent),
                                   separators=(",", ":")) + "\n")
        print(path)


if __name__ == "__main__":
    main()
