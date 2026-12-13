"""Check all sole vertices between authored keys, including both starts and stops."""
import csv
import json
import math
from pathlib import Path
import sys

from generate import (
    CYCLE, KEY_RATE, OFFSETS, SLOT, SPEED, TRANSITION, TRANSITION_BASE, WALK_TIME,
    route, transfer,
)


SOURCE = Path(__file__).parent / 'assets' / 'roe.thanim'


def transforms(joints, pose):
    world = []
    for joint, (offset, rotation, scale) in zip(joints, pose, strict=True):
        x, y, _ = offset
        rx, ry, z, w = rotation
        assert max(abs(rx), abs(ry)) < 1e-12 and scale == [1, 1, 1], 'planar fixture expected'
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


def sole_points(current, rest, hoof, verts):
    ox, oy, old = rest[hoof]
    x, y, angle = current[hoof]
    c, s = math.cos(angle-old), math.sin(angle-old)
    return [(x+c*(vx-ox)-s*(vy-oy), y+s*(vx-ox)+c*(vy-oy)) for vx, vy in verts]


def transitions(joints, samples, rest, hooves, soles):
    for animal, offset in enumerate(OFFSETS):
        for arrival in (False, True):
            label = f"animal {animal} {'arrival' if arrival else 'departure'}"
            key = round(KEY_RATE*(TRANSITION_BASE + SLOT*(2*animal + arrival)))
            start = WALK_TIME - TRANSITION if arrival else 0
            error, floor = 0, 0
            lifted = [0 for _ in hooves]
            for sample in range(round(TRANSITION*1000)+1):
                local = sample / 1000
                seconds = start + local
                frame = local*KEY_RATE
                index = int(frame)
                current = transforms(joints, pose_at(samples, key+index, frame-index))
                supports = 0
                for i, ((hoof, phase), verts) in enumerate(zip(hooves, soles, strict=True)):
                    anchor, lift, _ = transfer(seconds, phase+offset/CYCLE, arrival)
                    points = sole_points(current, rest, hoof, verts)
                    bottom = min(y for _, y in points)
                    floor = min(floor, bottom)
                    lifted[i] = max(lifted[i], bottom)
                    if lift < 1e-10:
                        supports += 1
                        error = max(error, *(max(abs(y), abs(x+route(seconds)-vx-anchor))
                                             for (x,y), (vx,_) in zip(points, verts, strict=True)))
                assert supports >= 2, (label, seconds, supports)
            assert error < .001 and floor > -.001 and min(lifted) > .09, (label, error, floor, lifted)
            print(f"{label}: {error*1000:.3f} mm contact/anchor error, "
                  f"{floor*1000:.3f} mm minimum sole Y, "
                  f"{min(lifted)*1000:.1f} mm weakest swing peak", file=sys.stderr)


def bedding(joints, rest, hooves):
    """Check the whole fold, including the joins and the wrap of the resting loop."""
    clips = json.loads(SOURCE.with_suffix('.thloco').read_bytes())['clips']
    previous = rest
    for name in ('lie-down', 'lying', 'lying', 'get-up'):
        for index, pose in enumerate(clips[name]['poses']):
            world = transforms(joints, pose)
            for h, _ in hooves:
                key = name, index, joints[h]['name']
                assert math.dist(world[h][:2], rest[h][:2]) < .001, key
                # Allow 4 cm for the skin around the knee and 2 m/s at 80 Hz.
                assert world[h-1][1] > .04, key
                for j in (h-2, h-1, h):
                    assert math.dist(world[j][:2], previous[j][:2]) < 2 / KEY_RATE, key
                    assert abs(math.remainder(world[j][2] - previous[j][2], math.tau)) < .1, key
            previous = world


def main():
    clip = json.loads(SOURCE.read_bytes())
    joints, samples = clip['joints'], clip['poses']
    walk_keys = round(CYCLE * KEY_RATE)
    duration = CYCLE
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
            ox, _, _ = rest[h]
            x, _, _ = current[h]
            points = sole_points(current, rest, h, verts)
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
    for pose in samples[walk_keys+1:round(2.4 * KEY_RATE)]:
        world = transforms(joints, pose)
        assert all(world[h] == rest[h] for h, _ in hooves), 'idle moved a bearing hoof'
    transitions(joints, samples, rest, hooves, sole)
    bedding(joints, rest, hooves)


if __name__ == '__main__':
    main()
