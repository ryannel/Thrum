#!/usr/bin/env python3
"""Bake the bare valley's periodic linear RGB rock-relief normal (stdlib only).

The terrain draws one detail normal on every tile level through COOKED-DRAW's slope-aligned
world projections. The top chart covers the floor and the side charts the shoulder and
cliffs, so the relief must read naturally on both without polygonal cell tiling. This bake
layers multi-scale periodic samples of the photographed rock face with domain-warped
value-noise fracture relief, avoiding Voronoi cell borders that read as cobblestone on open
ground. Write to the path given, or print the SHA-256 of the default file with --check.
"""
import argparse
from functools import lru_cache
import hashlib
import math
from pathlib import Path
import random
import struct
import zlib

HERE = Path(__file__).resolve().parent
DEFAULT = HERE / "rock-relief.linear.png"
SIZE = 256
TAU = math.tau
ROCK_SIZE = 128
ROCK = zlib.decompress((HERE / "rock-face-detail.gray.zlib").read_bytes())
# Reference metres per chart cycle. The binding may scale this without recooking.
REFERENCE_REPEAT_M = 5.2


def png(width, height, rgb):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    lines = b"".join(b"\0" + rgb[j * width * 3:(j + 1) * width * 3] for j in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(lines, 9)) + chunk(b"IEND", b""))


@lru_cache(maxsize=16384)
def hash_val(column, row, seed):
    rng = random.Random((column * 73856093) ^ (row * 19349663) ^ seed)
    return rng.uniform(-1.0, 1.0)


def value_noise(u, v, seed, period):
    """Periodic smooth value noise with integer period."""
    x, y = u * period, v * period
    ix, iy = math.floor(x), math.floor(y)
    fx, fy = x - ix, y - iy
    sx = fx * fx * (3.0 - 2.0 * fx)
    sy = fy * fy * (3.0 - 2.0 * fy)
    a = hash_val(ix % period, iy % period, seed)
    b = hash_val((ix + 1) % period, iy % period, seed)
    c = hash_val(ix % period, (iy + 1) % period, seed)
    d = hash_val((ix + 1) % period, (iy + 1) % period, seed)
    return (1.0 - sy) * ((1.0 - sx) * a + sx * b) + sy * ((1.0 - sx) * c + sx * d)


def rock(u, v):
    """Bilinear, wrapped sample of the photographed rock face, centred on zero."""
    x, y = (u % 1.0) * ROCK_SIZE, (v % 1.0) * ROCK_SIZE
    a, b = int(x), int(y)
    f, g = x - a, y - b
    at = lambda i, j: ROCK[(j % ROCK_SIZE) * ROCK_SIZE + i % ROCK_SIZE] / 255.0 - .5
    return ((1 - g) * ((1 - f) * at(a, b) + f * at(a + 1, b))
            + g * ((1 - f) * at(a, b + 1) + f * at(a + 1, b + 1)))


def relief(i, j):
    u, v = i / SIZE, j / SIZE
    # Isotropic domain-warped fractured rock & scree relief, periodic on [0, 1).
    # Must stay isotropic because COOKED-DRAW projects this same chart onto the
    # horizontal floor (p.xz) as well as steep side cliffs (p.xy, p.zy).
    wu = .08 * value_noise(u, v, 101, 2) + .04 * value_noise(u, v, 151, 4)
    wv = .08 * value_noise(u, v, 211, 2) + .04 * value_noise(u, v, 263, 4)
    # Broad and medium angular rock facets (non-directional, strong normal tilt through Mip 2).
    broad = value_noise(u + wu, v + wv, 307, 3)
    joint_a = 1.0 - abs(value_noise(u + wu, v + wv, 401, 4))
    joint_b = 1.0 - abs(value_noise(u - 0.85 * wv, v + 0.85 * wu, 521, 7))
    facets = (joint_a * joint_a - 0.45) * 0.58 + (joint_b * joint_b - 0.45) * 0.42
    # Medium-fine broken stone grain that survives Mip 1–2 cleanly.
    med = value_noise(u + 0.5 * wu, v - 0.5 * wv, 617, 10)
    # Photographed rock face at two rotated periodic scales for crisp walking-distance grain.
    photo_coarse = rock(u + wu * .30, v + wv * .30)
    photo_fine = rock(2 * u - v + .37, u + 2 * v + .19)
    return (.110 * broad + .150 * facets + .065 * med
            + .130 * photo_coarse + .075 * photo_fine)


def bake():
    heights = [[relief(i, j) for i in range(SIZE)] for j in range(SIZE)]
    rgb = bytearray()
    scale = SIZE / (2 * REFERENCE_REPEAT_M)
    for j in range(SIZE):
        for i in range(SIZE):
            # Height in metres at the reference repeat; central differences wrap.
            dx = (heights[j][(i + 1) % SIZE] - heights[j][(i - 1) % SIZE]) * scale
            dy = (heights[(j + 1) % SIZE][i] - heights[(j - 1) % SIZE][i]) * scale
            n = math.sqrt(1 + dx * dx + dy * dy)
            rgb.extend(round(128 + 127 * x / n) for x in (-dx, -dy, 1))
    return png(SIZE, SIZE, bytes(rgb))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, nargs="?", default=DEFAULT)
    parser.add_argument("--check", action="store_true", help="compare with the retained file")
    args = parser.parse_args()
    data = bake()
    if args.check:
        if DEFAULT.read_bytes() != data:
            raise SystemExit("retained rock relief differs from its bake")
        print(hashlib.sha256(data).hexdigest())
    else:
        args.output.write_bytes(data)
        print(hashlib.sha256(data).hexdigest())
