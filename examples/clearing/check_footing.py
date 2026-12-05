"""Check the clearing clip between authored keys against its flat support plane."""
import csv
import json
import math
from pathlib import Path
import sys


SOURCE = Path(__file__).parent / 'assets' / 'roe.thanim'
SPEED = .35 / (.66 * 1.2)


def transforms(joints, pose):
    world = []
    for joint, (offset, rotation, scale) in zip(joints, pose, strict=True):
        x, y, _ = offset
        rx, ry, z, w = rotation
        assert rx == ry == 0 and scale == [1, 1, 1], 'planar fixture expected'
        a = 2 * math.atan2(z, w)
        if joint['parent'] is not None:
            px, py, p = world[joint['parent']]
            c, s = math.cos(p), math.sin(p)
            x, y, a = px + c*x - s*y, py + s*x + c*y, p + a
        world.append((x, y, a))
    return world


def pose_at(poses, index, alpha):
    for (a, q, scale), (b, r, next_scale) in zip(poses[index], poses[(index+1) % len(poses)], strict=True):
        assert scale == next_scale
        start, end = math.atan2(q[2], q[3]), math.atan2(r[2], r[3])
        half = start + alpha * math.remainder(end-start, math.tau)
        yield ([x+(y-x)*alpha for x, y in zip(a,b, strict=True)], [0,0,math.sin(half),math.cos(half)], scale)


def main():
    clip = json.loads(SOURCE.read_bytes())
    joints, samples = clip['joints'], clip['poses']
    walk_keys = len(samples) // 2
    duration = clip['duration'] / 2
    poses = samples[:walk_keys]
    assert samples[walk_keys] == poses[0], 'closed walk endpoint'
    rest = transforms(joints, [j['rest'] for j in joints])
    hooves = [(i, phase) for (i, j), phase in zip(
        [(i,j) for i,j in enumerate(joints) if j['name'].endswith('/hoof')], [.75, .25, .50, 0], strict=True)]
    sole = [[v['position'][:2] for v in clip['vertices'] if v['position'][1] == 0
             and v['joints'][1] == h and v['weights'][1] == 1] for h, _ in hooves]
    assert all(len(verts) > 10 for verts in sole)
    stats = [{'stance': [], 'slide': [], 'swing': []} for _ in hooves]
    trace = csv.writer(sys.stdout, lineterminator='\n')
    trace.writerow(['phase', *(joints[h]['name']+' floor clearance metres' for h, _ in hooves)])
    for sample in range(len(poses)*20):
        index, fraction = divmod(sample, 20)
        loop = sample / (len(poses)*20)
        current = transforms(joints, pose_at(poses, index, fraction/20))
        row = []
        for (h, offset), verts, guard in zip(hooves, sole, stats, strict=True):
            ox, oy, old = rest[h]
            x, y, yaw = current[h]
            c, s = math.cos(yaw-old), math.sin(yaw-old)
            points = [(x+c*(vx-ox)-s*(vy-oy), y+s*(vx-ox)+c*(vy-oy)) for vx, vy in verts]
            low, high = min(p[1] for p in points), max(p[1] for p in points)
            row.append(low)
            phase = (loop+offset) % 1
            assert low >= -.001, (h, phase, low)
            if .011 <= phase <= .649:
                guard['stance'].append(max(abs(low), abs(high)))
                # Subtract planted ankle position, with world route advance.
                expected = ox + .35*(.5-phase/.66) + SPEED*loop*duration
                guard['slide'].append(abs(x + SPEED*loop*duration - expected))
            if .80 <= phase <= .86:
                guard['swing'].append(low)
        trace.writerow([round(loop, 6), *(round(y, 7) for y in row)])
    for (h, _), guard in zip(hooves, stats, strict=True):
        contact = max(guard['stance'])
        slide = max(guard['slide'])
        lift = min(guard['swing'])
        assert contact < .001 and slide < .001 and lift > .08, (contact, slide, lift)
        print(f"{joints[h]['name']}: {contact*1000:.3f} mm contact error, {slide*1000:.3f} mm slide, {lift*1000:.1f} mm swing clearance", file=sys.stderr)
    for pose in samples[walk_keys+1:]:
        world = transforms(joints, pose)
        assert all(world[h] == rest[h] for h, _ in hooves), 'idle moved a bearing hoof'


if __name__ == '__main__':
    main()
