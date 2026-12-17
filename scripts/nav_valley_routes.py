#!/usr/bin/env python3
"""Write the navigation selection's capture routes (NAVIGATION WP2.1 and WP2.2) for a bound forest valley.

Each route holds one camera pose over the walk from the ridge to the riverbank, in the moving-route format the
forest captures read, pinned to the binding's cooked publication. `nav-above`, `nav-above-low`,
`nav-walking-height` and `nav-gate-close` (the fallen log close up) are fixed views, captured with
THRUM_NAVIGATION_FROM=1500 (after the gate closed and the path was redrawn round it), since a fixed forest take
holds its first frames. The realtime take of the walk comes in two parts under the route frame cap:
`nav-walk-start` from the ridge past the gate's closing, and `nav-walk-finish`, captured with
THRUM_NAVIGATION_FROM=1200, on to the riverbank. A route's first eye must be its approach's camera, so
OUTPUT/binding is the binding again, its packets linked, with a valley.json that adds the views as approaches;
capture with THRUM_FOREST_BINDING=OUTPUT/binding.

With --routes it writes the views of WP7's route selection (THRUM_NAVIGATION=routes) instead: the keeper and the
stray set off at tick 120, the stray wades the marsh while the keeper skirts it, the keeper stands at the gate's
stop from tick 1386 and the gate opens at 1430 and shuts behind it at 1623, the keeper's goal moves at 1675, and
the stray arrives at 2067 and the keeper at 2124. `routes-above` and `routes-marsh-low` are fixed views to capture
at THRUM_NAVIGATION_FROM=700 (both walkers by the marsh); `routes-gate-low` at 1400 (the keeper at the shut gate)
and 1440 (the gate open); `routes-goal` at 1665 and 1720 (either side of the goal's move) and 2200 (both arrived).
The realtime take is `routes-walk-start` from 100 and `routes-walk-finish` from 1350.

With --wildlife it writes the views of NPC WP3's wildlife selection (THRUM_WILDLIFE=1) instead: 32 animals set
off from the top of the stand at tick 90, the log falls across their way near 594, the front of the herd reaches
the bank near 1800 and the herd stands spread along it from about 3700, while 56 birds circle above the stand.
Fixed views, with THRUM_WILDLIFE_FROM: `herd-ridge` at 700 (the herd in the stand below the ridge), `herd-above`
at 1500 (strung across the valley past the log), `herd-walking-height` at 1700 (coming through the posts
towards the eye), `herd-bank` at 3700 (standing along the bank), and `flock-floor` and `flock-ridge` at 600. The
realtime take is `herd-walk-start` from 0, `herd-walk-mid` from 1200 and `herd-walk-finish` from 2400, and
`flock-circle` from 600. NPC WP4's turns at the drinking spots and perches add `bank-across`, `bank-above` and
`perches`, fixed, and `bank-across-turns`, `bank-above-turns` and `perches-turns`, realtime, for any tick once
the herd stands on the bank.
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
ROUTES_START_END = 1400  # route selection, from tick 100: set-off, the marsh, up to the keeper at the gate
ROUTES_FINISH_END = 900  # from tick 1350: the gate, the goal's move and both arrivals
WILDLIFE_PART = 1320  # each realtime part of the wildlife crossing, under the route frame cap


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
    parser.add_argument("--routes", action="store_true", help="the route selection's views (WP7)")
    parser.add_argument("--links", action="store_true", help="the link selection's views (WP4)")
    parser.add_argument("--wildlife", action="store_true", help="the wildlife selection's views (NPC WP3)")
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
    if args.routes:
        g = lambda x, z: ground_height(args.binding, x, z)
        wide = ((7.0, g(7.0, -20.0) + 44.0, 4.0), (7.0, g(7.0, -21.0), -21.0))
        views = {
            "routes-above": (*wide, 60, 20),
            "routes-marsh-low": ((-6.0, g(-6.0, -8.0) + 1.7, -8.0), (8.0, g(8.0, -18.0), -18.0), 60, 20),
            "routes-gate-low": ((13.5, g(13.5, -27.0) + 1.7, -27.0), (18.0, g(18.0, -21.0) + 0.6, -21.0), 60, 20),
            "routes-goal": ((20.0, g(20.0, -16.0) + 16.0, -14.0), (24.0, g(24.0, -29.0), -29.0), 60, 20),
            "routes-walk-start": (*wide, ROUTES_START_END, ROUTES_START_END // 2),
            "routes-walk-finish": ((16.0, g(16.0, -22.0) + 32.0, -6.0), (18.0, g(18.0, -25.0), -25.0),
                                   ROUTES_FINISH_END, ROUTES_FINISH_END // 2),
        }
    if args.links:
        g = lambda x, z: ground_height(args.binding, x, z)
        views = {
            "links-above": ((-24.0, g(-24.0, -3.0) + 28.0, -24.0),
                            (-24.0, g(-24.0, -3.0) + 1.0, -3.5), 60, 20),
            "links-jump-low": ((-10.0, g(-10.0, 4.0) + 2.5, 4.0),
                               (-24.0, g(-24.0, -3.0) + 1.5, -3.0), 60, 20),
            "links-platform-low": ((-28.0, g(-28.0, -11.0) + 3.2, -11.0),
                                   (-36.5, g(-37.0, -3.0) + 1.8, -3.5), 60, 20),
            "links-walk": ((-23.0, g(-23.0, -3.0) + 18.0, -20.0),
                           (-25.0, g(-25.0, -3.0) + 1.0, -4.5), 1400, 700),
        }
    if args.wildlife:
        g = lambda x, z: ground_height(args.binding, x, z)
        ridge_eye = (40.0, g(40.0, 17.0) + 3.0, 17.0)
        views = {
            "herd-ridge": (ridge_eye, (18.0, g(18.0, 10.0), 10.0), 60, 20),
            "herd-above": ((8.0, g(8.0, 30.0) + 45.0, 30.0), (6.0, g(6.0, 6.0), 6.0), 60, 20),
            "herd-walking-height": ((-6.0, g(-6.0, 12.0) + 1.7, 12.0), (6.0, g(6.0, 8.0) + 0.5, 8.0), 60, 20),
            "herd-bank": ((4.0, g(4.0, 12.0) + 14.0, 12.0), (-8.0, g(-8.0, 0.0), 0.0), 60, 20),
            "flock-floor": ((4.0, g(4.0, 2.0) + 1.7, 2.0), (22.0, g(22.0, 8.0) + 14.0, 8.0), 60, 20),
            "flock-ridge": (ridge_eye, (20.0, g(20.0, 8.0) + 10.0, 8.0), 60, 20),
            "herd-walk-start": ((34.0, g(34.0, 24.0) + 14.0, 24.0), (21.0, g(21.0, 11.0), 11.0),
                                WILDLIFE_PART, WILDLIFE_PART // 2),
            "herd-walk-mid": ((13.0, g(13.0, 22.0) + 14.0, 22.0), (4.0, g(4.0, 8.0), 8.0),
                              WILDLIFE_PART, WILDLIFE_PART // 2),
            "herd-walk-finish": ((6.0, g(6.0, 16.0) + 14.0, 16.0), (-6.0, g(-6.0, 2.0), 2.0),
                                 WILDLIFE_PART, WILDLIFE_PART // 2),
            "flock-circle": ((40.0, g(40.0, 17.0) + 3.0, 17.0), (18.0, g(18.0, 6.0) + 20.0, 6.0),
                             WILDLIFE_PART, WILDLIFE_PART // 2),
        }
        # NPC WP4's turns at the bank's drinking spots and the stand's perches, once the herd stands
        # on the bank: from across the river, from above and of the perches, fixed and realtime.
        across = ((-30.0, g(-30.0, -3.0) + 2.5, -3.0), (-10.0, g(-10.0, -3.0) + 0.5, -3.0))
        above = ((-3.0, g(-3.0, -3.0) + 20.0, -3.0), (-11.0, g(-11.0, -3.0), -3.0))
        perches = ((3.0, g(3.0, 7.0) + 3.0, 7.0), (10.0, g(10.0, 7.0) + 3.0, 7.0))
        for name, (eye, target) in (("bank-across", across), ("bank-above", above), ("perches", perches)):
            views[name] = (eye, target, 60, 20)
            views[f"{name}-turns"] = (eye, target, WILDLIFE_PART, WILDLIFE_PART // 2)
        # NPC WP5.7's valley walker approach, flight and return, from across the river and from above.
        w_across = ((-38.0, g(-38.0, -4.0) + 9.0, -4.0), (-4.0, g(-4.0, -4.0) + 0.5, -4.0))
        w_above = ((-2.0, g(-2.0, -4.0) + 40.0, -14.0), (-3.0, g(-3.0, -3.0), -3.0))
        views["walker-across"] = (*w_across, WILDLIFE_PART, WILDLIFE_PART // 2)
        views["walker-above"] = (*w_above, WILDLIFE_PART, WILDLIFE_PART // 2)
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
