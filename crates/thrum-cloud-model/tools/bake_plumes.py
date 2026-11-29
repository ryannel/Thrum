#!/usr/bin/env python3
"""Bake the original connected updraft profiles used by the heaped field."""
from math import hypot
from pathlib import Path

SIDE = 17

# Each profile has a rising spine and a lower, laterally entrained shoulder.
# Knots are (height, x, z, radius), in the normalized plume frame.
PLUMES = (
    (
        ((0.00, -0.15, 0.04, 0.42), (0.27, -0.18, 0.01, 0.58),
         (0.48, -0.09, 0.00, 0.51), (0.67, -0.16, 0.07, 0.39),
         (0.82, -0.30, 0.11, 0.30), (0.97, -0.31, 0.12, 0.00)),
        ((0.08, 0.18, -0.08, 0.00), (0.25, 0.35, -0.13, 0.32),
         (0.49, 0.33, -0.10, 0.43), (0.66, 0.28, -0.02, 0.29),
         (0.79, 0.20, 0.00, 0.00)),
    ),
    (
        ((0.00, 0.03, -0.15, 0.46), (0.22, 0.05, -0.08, 0.49),
         (0.45, 0.13, 0.00, 0.57), (0.68, 0.19, 0.18, 0.43),
         (0.86, 0.13, 0.30, 0.27), (0.98, 0.07, 0.26, 0.00)),
        ((0.09, -0.13, 0.00, 0.00), (0.28, -0.29, 0.15, 0.38),
         (0.49, -0.43, 0.13, 0.36), (0.63, -0.37, 0.07, 0.23),
         (0.75, -0.20, 0.05, 0.00)),
    ),
    (
        ((0.00, -0.10, 0.05, 0.45), (0.21, 0.03, 0.12, 0.51),
         (0.44, 0.04, 0.07, 0.61), (0.66, 0.02, -0.08, 0.45),
         (0.84, 0.15, -0.21, 0.28), (0.97, 0.15, -0.15, 0.00)),
        ((0.09, 0.12, 0.02, 0.00), (0.19, 0.40, 0.04, 0.34),
         (0.36, 0.48, 0.10, 0.37), (0.53, 0.41, 0.23, 0.27),
         (0.70, 0.20, 0.16, 0.00)),
    ),
    (
        ((0.00, 0.12, -0.03, 0.38), (0.22, 0.09, -0.13, 0.53),
         (0.43, 0.01, -0.16, 0.56), (0.63, -0.14, -0.10, 0.48),
         (0.83, -0.27, -0.04, 0.29), (0.99, -0.25, -0.04, 0.00)),
        ((0.13, 0.01, 0.07, 0.00), (0.27, 0.21, 0.26, 0.28),
         (0.48, 0.27, 0.31, 0.40), (0.66, 0.18, 0.29, 0.27),
         (0.81, -0.03, 0.26, 0.00)),
    ),
)


def smooth(value):
    return value * value * (3.0 - 2.0 * value)


def updraft(knots, x, y, z):
    for first, second in zip(knots, knots[1:]):
        if first[0] <= y <= second[0]:
            t = smooth((y - first[0]) / (second[0] - first[0]))
            cx, cz, radius = (a + (b - a) * t for a, b in zip(first[1:], second[1:]))
            return radius - hypot(x - cx, z - cz)
    return -1.0


def voxel(profile, x, y, z):
    a, b = (updraft(spine, x, y, z) for spine in profile)
    # Interacting updrafts admit entrained air together across the shoulder.
    delta = max(0.0, 0.16 - abs(a - b))
    depth = max(a, b) + delta * delta / 0.64
    radial = hypot(x, z)
    # Fit the sampled support inside the lattice site's admitted bounds.
    mask = max(0.0, 0.87 - radial)
    return round(255 * min(1.0, max(0.0, min(depth, mask) / 0.36)))


def bake():
    samples = bytearray()
    for profile in PLUMES:
        for j in range(SIDE):
            y = j / (SIDE - 1)
            for k in range(SIDE):
                z = 2 * k / (SIDE - 1) - 1
                for i in range(SIDE):
                    x = 2 * i / (SIDE - 1) - 1
                    samples.append(voxel(profile, x, y, z))
    return samples


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[1] / "src/field/plume-profiles.bin"
    target.write_bytes(bake())
