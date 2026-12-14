"""Read the ridge's scene-linear row and trace the central view cells through the saved ground band."""
import json
import math
from pathlib import Path
import struct


def row(path):
    frame = path.read_bytes()
    assert len(frame) == 1280 * 720 * 8
    for offset in range(-80, 81, 4):
        rgb = struct.unpack_from("<3e", frame, (360 * 1280 + 640 + offset) * 8)
        print(path.name, offset, *rgb)


def sample(data, width, height, x, y, z):
    return struct.unpack_from("<4e", data, ((z * height + y) * width + x) * 8)


def interpolate(u):
    i = math.floor(u)
    return ((i, 1 - (u-i)), (i+1, u-i))


def shadow(band, point):
    # Coordinates are relative to the snapped field centre.
    x, y, z = point
    corners = [(i, j, a*b) for i, a in interpolate(32+x/80)
               for j, b in interpolate(32+z/80)]
    ground = sum(w*sample(band, 65, 65, i, j, 0)[1] for i, j, w in corners)
    return sum(w*f*sample(band, 65, 65, i, j, k)[2] for i, j, w in corners
               for k, f in interpolate(max(0, y-ground)/12))


def trace(directory, station):
    heights = json.loads(Path("tmp/ridge/heights.json").read_text())
    angle = math.radians(4.2)
    for x in (0, 75):
        clearance = [(d, 2+d*math.tan(angle)-heights[(500-d)//5*129+(320+x)//5])
                     for d in range(0, 501, 5)]
        hit = next(((d-5+5*a/(a-b))/math.cos(angle)
                    for (_, a), (d, b) in zip(clearance, clearance[1:]) if a > 0 >= b), None)
        print("station, eye ray hit, least vertical clearance", x, hit, min(clearance, key=lambda p:p[1]))
        if x == station:
            cutoff = hit or 500.0
    offset = station - round(station/80)*80
    band = (directory/"band").read_bytes()
    medium = (directory/"medium").read_bytes()
    assert len(medium) == 160*90*40*8
    pitch = math.atan(0.0734)
    for col in (79, 80):
        for line in (44, 45):
            u, v = [(i+0.5)*math.tan(math.radians(17))/45 for i in (col-80, 44-line)]
            ray = u, math.sin(pitch)+v*math.cos(pitch), -math.cos(pitch)+v*math.sin(pitch)
            ray = [r/math.hypot(*ray) for r in ray]
            total, throughput = 0, 1
            for layer in range(40):
                start, end = [500*(k/40)**2 for k in (layer, layer+1)]
                if start >= cutoff:
                    break
                extinction, direct, ambient, _ = sample(medium, 160, 90, col, line, layer)
                visible = 0
                for t, w in ((0.112701665, 5), (0.5, 8), (0.887298335, 5)):
                    d = start + t*(end-start)
                    visible += w/18*shadow(band, (offset+d*ray[0], 2+d*ray[1], d*ray[2]))
                # Diagnostic per unit incident light, excluding dry air. Match the finite read's
                # interpolation between cumulative samples at the two interval boundaries.
                weight = min(1, (cutoff-start)/(end-start))
                loss = -math.expm1(-extinction*(end-start))
                total += weight*throughput*visible*direct*loss/max(extinction, 1e-12)
                throughput *= 1-loss
                print(col, line, layer, start, end, extinction, direct, ambient, visible, total)


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--station", type=int, choices=[0, 75], default=0)
    parser.add_argument("directories", nargs="+", type=Path)
    args = parser.parse_args()
    for arg in args.directories:
        folder = Path(arg)
        print(folder)
        for frame in sorted(folder.glob("*.rgba16f")):
            row(frame)
        if (folder/"band").exists():
            trace(folder, args.station)
