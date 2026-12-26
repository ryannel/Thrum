#!/usr/bin/env python3
"""Bake the shapes of heaped cloud: how deep each voxel of a unit box lies under a heap's hull.

A heap is a few thermals on one level base. Each is a stack of lobes, wide at the foot and round at
the top, and carries smaller lobes on its crown and its sides. The hull is their union. The finer
billows come from noise as the cloud is drawn (src/field/billow.rs).

    python3 crates/thrum-cloud-model/tools/bake_plumes.py
"""
from math import cos, sin, sqrt, tau
from pathlib import Path

SIDE = 33
SHAPES = 8
# The depth under the hull at which a heap is solid, in half widths of the box.
FADE = 0.24
MASK = 0xFFFFFFFF


def draws(shape):
    """Numbers in 0..1 that are the same on every machine."""
    count = 0
    while True:
        count += 1
        x = (shape * 0x9E3779B1 + count * 0x85EBCA77 + (900 + 131 * 7) * 0x27D4EB2F) & MASK
        x = ((x ^ (x >> 15)) * 0x2C1B3C6D) & MASK
        x = ((x ^ (x >> 12)) * 0x297A2D39) & MASK
        yield (x ^ (x >> 15)) / 4294967296


def mix(a, b, t):
    return a + (b - a) * t


def heap(shape):
    """The lobes of one heap, each a centre and three radii in x, height and z."""
    source = draws(shape)

    def draw(low=0.0, high=1.0):
        return low + (high - low) * next(source)

    # A tall mound and lower ones round it, all widest near the base they share.
    mounds = [(draw(-.08, .08), draw(-.08, .08), draw(.44, .56), draw(.70, .82))]
    turn = draw(0, tau)
    around = 3 + int(draw(0, 3))
    for i in range(around):
        turn += tau * draw(.30, .46)
        out, small = draw(.34, .52), i / around
        mounds.append((out * cos(turn), out * sin(turn), mix(.40, .26, small) * draw(.85, 1.15),
                       mix(.58, .26, small) * draw(.8, 1.2)))
    lobes = []
    for x, z, wide, tall in mounds:
        foot = .22 * tall
        rise = tall - foot
        lobes.append(((x, foot, z), (wide, rise, wide)))
        first, count = draw(0, tau), 11
        for i in range(count):
            # Billows that stand out of the mound, evenly round it and smaller near its top.
            up = (i + draw(.2, .8)) / count
            angle = first + i * 2.39996
            flank = sqrt(1 - up * up)
            size = mix(.46, .32, up) * draw(.8, 1.2) * wide
            lobes.append(((x + .84 * wide * flank * cos(angle), foot + .86 * rise * up, z + .84 * wide * flank * sin(angle)),
                          (size, size * draw(.8, 1.0), size)))
    return lobes


def depth(lobes, point):
    """How deep the point lies in the union of the lobes. Below zero is outside."""
    return max((1 - sqrt(sum(((p - c) / r) ** 2 for p, c, r in zip(point, centre, radii)))) * min(radii)
               for centre, radii in lobes)


def bake():
    out = bytearray()
    last = SIDE - 1
    for shape in range(SHAPES):
        lobes = heap(shape)
        for j in range(SIDE):
            for k in range(SIDE):
                for i in range(SIDE):
                    x, y, z = 2 * i / last - 1, j / last, 2 * k / last - 1
                    border = min(1 - sqrt(x * x + z * z), 2 * (1 - y))
                    inside = 0 if border <= 0 else min(border, depth(lobes, (x, y, z)))
                    out.append(round(255 * min(1, max(0, inside / FADE))))
    return out


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[1] / "src/field/plume-profiles.bin"
    target.write_bytes(bake())
