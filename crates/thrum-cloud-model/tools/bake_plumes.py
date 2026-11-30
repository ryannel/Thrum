#!/usr/bin/env python3
"""Bake connected banks in the shared local cloud profile grid."""
from math import cos, sin, sqrt
from pathlib import Path

SIDE = 17

# Each tuple is a centre and three radii in the local frame (x, height, z).
# A shallow lower body ties crowns together without filling their upper saddles.
BANKS = (
    (
        ((0, .22, .00), (.86, .26, .60)),
        ((-.41, .38, .05), (.43, .33, .49)),
        ((.15, .41, -.15), (.49, .40, .46)),
        ((.48, .29, .23), (.35, .23, .35)),
        ((-.09, .32, .39), (.33, .23, .34)),
    ),
    (
        ((-.08, .26, .03), (.84, .28, .61)),
        ((-.34, .53, -.14), (.44, .40, .48)),
        ((.31, .44, .16), (.46, .36, .52)),
        ((.08, .42, -.37), (.32, .27, .34)),
        ((-.20, .34, .43), (.34, .27, .33)),
        ((.57, .26, -.19), (.32, .22, .31)),
    ),
    (
        ((.05, .28, -.10), (.79, .29, .63)),
        ((-.32, .47, .15), (.48, .36, .51)),
        ((.35, .51, -.18), (.45, .42, .48)),
        ((-.43, .30, -.35), (.38, .25, .33)),
        ((.27, .34, .32), (.41, .32, .40)),
    ),
    (
        ((.06, .23, .04), (.87, .24, .65)),
        ((-.43, .29, -.12), (.43, .26, .48)),
        ((.12, .35, -.25), (.45, .33, .44)),
        ((.43, .30, .24), (.44, .28, .41)),
        ((-.17, .25, .42), (.36, .21, .35)),
    ),
)


def inside(point, centre, radius):
    return 1.0 - sqrt(sum(((p - c) / r) ** 2 for p, c, r in zip(point, centre, radius)))


def voxel(profile, x, y, z):
    # Warp in 3D before taking the union. The varying displacement breaks
    # ellipsoidal arcs without cutting the entire crown at one height.
    point = (
        x + .057 * sin(13 * y + 7 * z) + .029 * cos(14 * x - 9 * z),
        y + .036 * sin(11 * x + 9 * z) + .029 * cos(19 * z - 8 * y),
        z + .063 * sin(8 * x - 11 * y) + .021 * cos(17 * z + 6 * x),
    )
    depth = max(inside(point, centre, radius) for centre, radius in profile)
    border = min(1.0 - abs(x), 1.0 - abs(z), 2.0 * (1.0 - y))
    return round(255 * min(1.0, max(0.0, min(depth, border) / .34)))


def bake():
    return bytearray(
        voxel(profile, 2 * i / (SIDE - 1) - 1, j / (SIDE - 1), 2 * k / (SIDE - 1) - 1)
        for profile in BANKS
        for j in range(SIDE)
        for k in range(SIDE)
        for i in range(SIDE)
    )


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[1] / "src/field/plume-profiles.bin"
    target.write_bytes(bake())
