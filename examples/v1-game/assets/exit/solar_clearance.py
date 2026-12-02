"""Geometry check of the game's dusk Sun against the shipped heightfields."""

import bisect
from copy import copy
import math
import re
import subprocess
from pathlib import Path

import generate as valley


def sun_rays(centre, angular_radius):
    centre = valley.unit(centre)
    right = valley.unit(valley.cross(centre, (0, 1, 0)))
    up = valley.cross(right, centre)
    yield centre
    for point in range(8):
        phase = math.tau * point / 8
        yield tuple(c * math.cos(angular_radius) + math.sin(angular_radius)
                    * (r * math.cos(phase) + u * math.sin(phase))
                    for c, r, u in zip(centre, right, up))


def intersects(eye, ray, points):
    a, b, c = points
    ab, ac = valley.sub(b, a), valley.sub(c, a)
    p = valley.cross(ray, ac)
    divisor = valley.dot(ab, p)
    if abs(divisor) < 1e-10:
        return False
    offset = valley.sub(eye, a)
    u = valley.dot(offset, p) / divisor
    if not -1e-10 <= u <= 1 + 1e-10:
        return False
    q = valley.cross(offset, ab)
    v = valley.dot(ray, q) / divisor
    return v >= -1e-10 and u + v <= 1 + 1e-10 and valley.dot(ac, q) / divisor > 0


def blocked(terrain, eye, ray):
    # The projected ray crosses a finite list of grid boundaries. Test both
    # actual indexed triangles of each crossed cell, not a resampled field.
    x, _, z = eye
    vx, _, vz = ray
    assert vx < 0
    end = (terrain.xs[0] - x) / vx
    boundaries = [0., end]
    boundaries.extend(t for plane in terrain.xs if 0 < (t := (plane - x) / vx) < end)
    if vz:
        boundaries.extend(t for depth in terrain.depths if 0 < (t := (-depth - z) / vz) < end)
    cuts = sorted(set(boundaries))
    for a, b in zip(cuts, cuts[1:]):
        t = (a + b) * .5
        i = bisect.bisect_right(terrain.xs, x + vx * t) - 1
        j = bisect.bisect_right(terrain.depths, -z - vz * t) - 1
        if not (0 <= i < len(terrain.xs) - 1 and 0 <= j < len(terrain.depths) - 1):
            break
        offset = 2 * (j * (len(terrain.xs) - 1) + i)
        for tri in terrain.triangles[offset:offset + 2]:
            if intersects(eye, ray, tuple(terrain.positions[k] for k in tri)):
                return True
    return False


def verify_sun(exit_terrain, valley_terrain, eye):
    # Ask the public fixture the game uses for its solar directions. The
    # angle is authoring data from the renderer's shared shader constant.
    repo = Path(__file__).resolve().parents[4]
    rows = subprocess.check_output(
        ['cargo', 'run', '--quiet', '--locked', '--offline', '-p', 'v1-game',
         '--example', 'exit_sun_directions'], cwd=repo, text=True).splitlines()
    source = (repo / 'crates/thrum-render/src/shader_constants.rs').read_text()
    radius = float(re.search(r'const SUN_ANGULAR_RADIUS: f32 = ([\d._]+);', source)[1])
    directions = {int(hour): tuple(map(float, (x, y, z))) for hour, x, y, z in
                  (row.split() for row in rows)}
    assert list(directions) == list(range(1720, 1791))

    def occlusion(terrain, step):
        return [blocked(terrain, eye, ray) for ray in sun_rays(directions[step], radius)]

    blocked_by_hour = {}
    for step in directions:
        expected = occlusion(valley_terrain, step)
        actual = occlusion(exit_terrain, step)
        assert actual == expected, f'Sun occlusion at {step/100:.2f} h: valley {expected}, exit {actual}'
        blocked_by_hour[step] = sum(actual)
    assert blocked_by_hour[1740] == 0 and blocked_by_hour[1790] == 9

    # Near the 17.5 h centre line, raise the nearest grid vertex into its
    # path. The centre, normally clear, must be refused by the same oracle.
    ray = next(sun_rays(directions[1750], radius))
    t = (-1050 - eye[0]) / ray[0]
    px, pz = eye[0] + ray[0] * t, eye[2] + ray[2] * t
    index = min(range(len(exit_terrain.positions)),
                key=lambda i: (exit_terrain.positions[i][0] - px)**2
                + (exit_terrain.positions[i][2] - pz)**2)
    control = copy(exit_terrain)
    control.positions = exit_terrain.positions.copy()
    x, _, z = control.positions[index]
    control.positions[index] = (x, eye[1] + ray[1] * t + 200, z)
    assert not occlusion(valley_terrain, 1750)[0] and occlusion(control, 1750)[0], (
        'raising one vertex did not change the clear 17.5 h centre sight line')

    print(f'Sun: 639 sight lines match the valley, radius {radius:.8f} rad; '
          f'17.4 h clear, 17.9 h hidden; 17.5 h raised vertex {index} refused')
    print('Blocked rays from first contact:', ' '.join(
        f'{step/100:.2f}h={count}/9' for step, count in blocked_by_hour.items() if count))
