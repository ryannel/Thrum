"""The glade the herd is judged in: ground with a pool, turf, tall grass, spruces and a dead snag.

Context for the audition, built with the herd so the scene restores whole. `examples/clearing/src/fauna.rs`
places it and holds the same pool outline and flat ground.
"""
import json
import math
from pathlib import Path
import random
import struct

import numpy as np

from sculpt import noise, write_png_rgba

# The pool: a rounded box about its centre, matching `fauna.rs`.
POOL, REACH = (25.0, -5.4), (10.0, 5.0)


def fbm(p, octaves):
    total = sum(0.5 ** (k + 1) * noise(p * 2.03 ** k + 17.0 * k) for k in range(octaves))
    return total / (1 - 0.5 ** octaves)


def inside(x, z):
    """How far into the pool a place is, in metres; negative on land."""
    r = (abs((x - POOL[0]) / REACH[0]) ** 4 + abs((z - POOL[1]) / REACH[1]) ** 4) ** 0.25
    return (1 - r) * REACH[1]


def smooth(u):
    u = min(1.0, max(0.0, u))
    return u * u * (3 - 2 * u)


def height(x, z):
    """Flat where the animals go, shelving into the pool and rising to the trees."""
    wet = inside(x, z) + 0.08
    if wet > 0:
        return -min(1.1, 0.26 * wet ** 1.15)
    away = math.hypot(max(0.0, abs(x) - 44), max(0.0, abs(z) - 13)) if z > -12 else math.hypot(max(0.0, abs(x) - 44), -12 - z)
    roll = 0.5 + 0.5 * math.sin(x * 0.071 + 1.3 * math.sin(z * 0.043)) * math.cos(z * 0.083)
    return smooth(away / 34) * (3.0 + 5.0 * roll) + smooth(away / 9) * 0.35 * roll


def write(folder, name, positions, normals, uvs, indices):
    parts = [np.asarray(a, "<f4").tobytes() for a in (positions, normals, uvs)] + [np.asarray(indices, "<u4").tobytes()]
    p = np.asarray(positions, "<f4")
    views, at = [], 0
    for i, part in enumerate(parts):
        views.append(dict(buffer=0, byteOffset=at, byteLength=len(part), target=34963 if i == 3 else 34962))
        at += len(part)
    count = len(p)
    doc = dict(asset=dict(version="2.0"), scene=0, scenes=[dict(nodes=[0])], nodes=[dict(mesh=0)],
               meshes=[dict(primitives=[dict(attributes=dict(POSITION=0, NORMAL=1, TEXCOORD_0=2), indices=3)])],
               buffers=[dict(uri=f"{name}.bin", byteLength=at)], bufferViews=views,
               accessors=[dict(bufferView=0, componentType=5126, count=count, type="VEC3",
                               min=p.min(0).tolist(), max=p.max(0).tolist()),
                          dict(bufferView=1, componentType=5126, count=count, type="VEC3"),
                          dict(bufferView=2, componentType=5126, count=count, type="VEC2"),
                          dict(bufferView=3, componentType=5125, count=len(indices), type="SCALAR")])
    (folder / f"{name}.bin").write_bytes(b"".join(parts))
    (folder / f"{name}.gltf").write_text(json.dumps(doc, separators=(",", ":")) + "\n")


class Mesh:
    def __init__(self):
        self.p, self.n, self.t, self.i = [], [], [], []

    def add(self, points, normals, uvs, triangles, both=False):
        a = len(self.p)
        self.p += [[round(c, 5) for c in p] for p in points]
        self.n += [[round(c, 5) for c in n] for n in normals]
        self.t += [[round(c, 5) for c in t] for t in uvs]
        for x, y, z in triangles:
            self.i += [a + x, a + y, a + z] + ([a + x, a + z, a + y] if both else [])

    def save(self, folder, name):
        write(folder, name, self.p, self.n, self.t, self.i)


def ground(folder):
    fine = [-150 + 5 * i for i in range(21)] + [-48 + 1.0 * i for i in range(63)]
    xs = sorted(set(fine + [15 + 0.25 * i for i in range(81)] + [36 + 3 * i for i in range(39)]))
    zs = sorted(set([-150 + 5 * i for i in range(27)] + [-20 + 1.0 * i for i in range(9)]
                    + [-11 + 0.2 * i for i in range(56)] + [0.5 + 1.0 * i for i in range(30)] + [32 + 5 * i for i in range(24)]))
    mesh, e = Mesh(), 0.05
    points, normals, uvs = [], [], []
    for z in zs:
        for x in xs:
            n = (height(x - e, z) - height(x + e, z), 2 * e, height(x, z - e) - height(x, z + e))
            k = math.sqrt(sum(c * c for c in n))
            points.append((x, height(x, z), z))
            normals.append([c / k for c in n])
            uvs.append((x / 3.2, z / 3.2))
    w = len(xs)
    triangles = []
    for r in range(len(zs) - 1):
        for c in range(w - 1):
            a = r * w + c
            triangles += [(a, a + w, a + 1), (a + 1, a + w, a + w + 1)]
    mesh.add(points, normals, uvs, triangles)
    mesh.save(folder, "glade")


def grass(folder, name, blades, tall, width, seeds, size=2.0, seed=1):
    """A square of grass: bent blades in tufts, lit as the ground under them is lit."""
    draw = random.Random(seed)
    mesh = Mesh()
    tufts = [(draw.uniform(-size / 2, size / 2), draw.uniform(-size / 2, size / 2), draw.uniform(0.6, 1.15)) for _ in range(blades // 7)]
    for b in range(blades):
        tx, tz, tk = tufts[b % len(tufts)]
        x, z = tx + draw.gauss(0, 0.045), tz + draw.gauss(0, 0.045)
        h = tall * tk * draw.uniform(0.55, 1.1)
        turn, lean = draw.uniform(0, math.tau), draw.uniform(0.15, 0.75)
        fx, fz = math.cos(turn), math.sin(turn)
        w = width * draw.uniform(0.7, 1.2)
        hue = draw.random()
        points, normals, uvs = [], [], []
        for k in range(3):
            u = k / 3
            out, up = h * lean * u * u, h * u * (1 - 0.25 * lean * u)
            for s in (-1, 1):
                points.append((x + fx * out - fz * s * w * (1 - 0.35 * u), up - 0.004, z + fz * out + fx * s * w * (1 - 0.35 * u)))
                normals.append((0.42 * fx - 0.2 * fz * s, 0.88, 0.42 * fz + 0.2 * fx * s))
                uvs.append((hue, 1 - u))
        points.append((x + fx * h * lean, h * (1 - 0.25 * lean), z + fz * h * lean))
        normals.append((0.42 * fx, 0.9, 0.42 * fz))
        uvs.append((hue, 0.02))
        mesh.add(points, normals, uvs, [(0, 1, 2), (1, 3, 2), (2, 3, 4), (3, 5, 4), (4, 5, 6)], both=True)
    mesh.save(folder, name)


def spruce(folder, name, seed, tall=11.0):
    """A spruce of drooping sprays on whorled boughs."""
    draw = random.Random(seed)
    mesh = Mesh()
    ring = 9
    points, normals, uvs = [], [], []
    for y, r in ((-0.4, 0.26), (0.5, 0.19), (tall * 0.5, 0.11), (tall, 0.012)):
        for k in range(ring):
            a = math.tau * k / ring
            points.append((r * math.cos(a), y, r * math.sin(a)))
            normals.append((math.cos(a), 0, math.sin(a)))
            uvs.append((0.97, 0.5))
    mesh.add(points, normals, uvs, [t for q in range(3) for k in range(ring) for t in
                                    ((q * ring + k, (q + 1) * ring + k, q * ring + (k + 1) % ring),
                                     (q * ring + (k + 1) % ring, (q + 1) * ring + k, (q + 1) * ring + (k + 1) % ring))])
    y = 0.9
    while y < tall - 0.15:
        share = 1 - y / tall
        reach = (0.25 + 2.35 * share ** 0.85) * (0.7 if y < 1.5 else 1)
        count = 6 + int(4 * share)
        start = draw.uniform(0, math.tau)
        for k in range(count):
            a = start + math.tau * (k + draw.uniform(-0.28, 0.28)) / count
            length = reach * draw.uniform(0.72, 1.12)
            droop = 0.16 + 0.34 * share + draw.uniform(-0.08, 0.08)
            ca, sa = math.cos(a), math.sin(a)
            steps = max(3, int(length / 0.19))
            for q in range(1, steps + 1):
                u = q / steps
                at = (ca * length * u, y - length * droop * u + 0.24 * length * u ** 3, sa * length * u)
                span = (0.20 + 0.36 * length * 0.45) * (1.05 - 0.75 * u) * draw.uniform(0.8, 1.2)
                for s in (-1, 1):
                    sweep = 0.75 + draw.uniform(-0.15, 0.15)
                    dx, dz = ca * sweep - sa * s, sa * sweep + ca * s
                    d = math.hypot(dx, dz)
                    dx, dz = dx / d, dz / d
                    w = 0.105 + 0.06 * draw.random()
                    tip = (at[0] + dx * span, at[1] - span * 0.42, at[2] + dz * span)
                    mid = (at[0] + dx * span * 0.45, at[1] - span * 0.06, at[2] + dz * span * 0.45)
                    side = (-dz * w, 0.0, dx * w)
                    n = (ca * 0.55 + dx * 0.2, 0.75, sa * 0.55 + dz * 0.2)
                    hue = draw.uniform(0.0, 0.85)
                    mesh.add([at, tuple(m + c for m, c in zip(mid, side)), tuple(m - c for m, c in zip(mid, side)), tip],
                             [n] * 4, [(hue, 0.95 - 0.55 * u), (hue, 0.6 - 0.4 * u), (hue, 0.6 - 0.4 * u), (hue, 0.25 - 0.2 * u)],
                             [(0, 1, 2), (1, 3, 2)], both=True)
        y += 0.20 + 0.20 * share + draw.uniform(-0.03, 0.03)
    mesh.save(folder, name)


def snag(folder):
    """A dead standing trunk, broken at the top, whose stub of a bough is the hawk's perch: the
    bough's upper side passes through the model's origin and runs along Z, across the bird."""
    draw = random.Random(5)
    mesh = Mesh()

    def limb(path, sides, rough, v0=0.0, cap=True):
        points, normals, uvs = [], [], []
        far = v0
        for i, (at, r) in enumerate(path):
            a, b = path[max(0, i - 1)][0], path[min(len(path) - 1, i + 1)][0]
            d = [q - p for p, q in zip(a, b)]
            k = math.sqrt(sum(c * c for c in d))
            d = [c / k for c in d]
            u = (1.0, 0.0, 0.0) if abs(d[0]) < 0.8 else (0.0, 0.0, 1.0)
            e = [d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]]
            k = math.sqrt(sum(c * c for c in e))
            e = [c / k for c in e]
            f = [e[1] * d[2] - e[2] * d[1], e[2] * d[0] - e[0] * d[2], e[0] * d[1] - e[1] * d[0]]
            if i:
                far += math.dist(path[i - 1][0], at)
            for s in range(sides + 1):
                t = math.tau * s / sides
                q = 1 + rough * (0.5 * math.sin(3 * t + i * 0.35) + 0.35 * math.sin(7 * t - i * 0.6) + 0.25 * math.sin(13 * t + i))
                n = [math.cos(t) * x + math.sin(t) * z for x, z in zip(e, f)]
                points.append([c + r * q * m for c, m in zip(at, n)])
                normals.append(n)
                uvs.append((s / sides * max(1, round(sides / 14)), far * 1.3))
        w = sides + 1
        tri = [t for i in range(len(path) - 1) for s in range(sides) for t in
               ((i * w + s, (i + 1) * w + s, i * w + s + 1), (i * w + s + 1, (i + 1) * w + s, (i + 1) * w + s + 1))]
        if cap:
            points.append(path[-1][0])
            normals.append(d)
            uvs.append((0.5, far))
            tri += [((len(path) - 1) * w + s, len(points) - 1, (len(path) - 1) * w + s + 1) for s in range(sides)]
        mesh.add(points, normals, uvs, tri)

    top = -0.16
    trunk = []
    for i in range(27):
        y = -3.35 + i * (3.35 + top) / 26
        u = i / 26
        r = 0.135 * (1 - 0.35 * u) + 0.16 * math.exp(-(y + 3.35) / 0.28)
        trunk.append(((0.02 * math.sin(2.1 * y), y, 0.42 + 0.05 * math.sin(1.3 * y + 1)), r))
    limb(trunk, 26, 0.10, cap=False)
    # The break: long splinters round the rim.
    centre, r = trunk[-1]
    for k in range(11):
        a = math.tau * k / 11 + draw.uniform(-0.15, 0.15)
        h = 0.03 + 0.10 * max(0.0, math.cos(a - 1.0)) + draw.uniform(0, 0.05)
        p = (centre[0] + r * 0.72 * math.cos(a), centre[1], centre[2] + r * 0.72 * math.sin(a))
        limb([((p[0], p[1] - 0.12, p[2]), 0.034), (p, 0.030), ((p[0] + 0.01, p[1] + h * 0.6, p[2]), 0.017), ((p[0], p[1] + h, p[2] + 0.01), 0.002)], 6, 0.12)
    # The perch bough, level where the hawk stands.
    limb([((0.0, -0.50, 0.42), 0.050), ((0.0, -0.27, 0.33), 0.040), ((0.0, -0.10, 0.22), 0.033), ((0.0, -0.034, 0.11), 0.028), ((0.0, -0.026, 0.0), 0.026),
          ((0.0, -0.026, -0.14), 0.024), ((0.01, -0.020, -0.30), 0.021), ((0.015, 0.0, -0.46), 0.015), ((0.01, 0.02, -0.55), 0.004)], 14, 0.05)
    limb([((0.0, -0.95, 0.44), 0.045), ((0.16, -0.86, 0.50), 0.030), ((0.40, -0.70, 0.56), 0.016), ((0.52, -0.58, 0.55), 0.004)], 9, 0.08)
    mesh.save(folder, "snag")


def paint(folder):
    """The ground, the grass's gradient of root to tip across its hues, and grey dead wood."""
    def save(name, rgb):
        rgba = np.full((*rgb.shape[:2], 4), 255, np.uint8)
        rgba[..., :3] = np.clip(rgb * 255 + 0.5, 0, 255).astype(np.uint8)
        write_png_rgba(folder / name, rgba)

    def tiled(size, scale, seed, octaves=5, stretch=1.0):
        """Noise that repeats: a torus walked through solid noise."""
        a, b = np.meshgrid(np.arange(size) / size * math.tau, np.arange(size) / size * math.tau)
        q = np.stack([np.cos(a) + 2.3 * np.cos(b) * stretch, np.sin(a) + seed, np.sin(b) * 2.3 * stretch + 0.4 * np.cos(b)], -1).reshape(-1, 3)
        return fbm(q * scale, octaves).reshape(size, size)

    mix = lambda a, b, w: np.asarray(a) * (1 - w[..., None]) + np.asarray(b) * w[..., None]
    broad, fine = tiled(1024, 2.0, 3), tiled(1024, 14.0, 9, 4)
    c = mix((0.250, 0.255, 0.115), (0.375, 0.345, 0.170), np.clip(broad * 1.4 - 0.2, 0, 1))
    c = mix(c, (0.270, 0.210, 0.145), np.clip((0.42 - broad) * 5, 0, 0.8))
    save("glade-ground.png", c * (0.55 + 0.9 * fine)[..., None])
    u, v = np.meshgrid((np.arange(64) + 0.5) / 64, (np.arange(64) + 0.5) / 64)
    blade = mix((0.320, 0.380, 0.125), (0.60, 0.52, 0.26), np.clip((u - 0.45) * 2.2, 0, 1))
    save("glade-grass.png", blade * (0.42 + 0.72 * (1 - v))[..., None])
    needle = mix((0.150, 0.215, 0.115), (0.225, 0.265, 0.125), u)
    needle = np.where((u > 0.93)[..., None], np.array((0.27, 0.21, 0.165)), needle * (0.35 + 0.95 * (1 - v))[..., None])
    save("glade-needles.png", needle)
    x, y = np.meshgrid(np.arange(512) / 512, np.arange(512) / 512)
    ring = np.stack([np.cos(x * math.tau) * 2.2, y * 0.0 + np.sin(y * math.tau) * 0.8, np.sin(x * math.tau) * 2.2 + np.cos(y * math.tau) * 0.8], -1).reshape(-1, 3)
    grain, broad = fbm(ring * [9, 1.4, 9], 5).reshape(512, 512), fbm(ring * 1.7, 3).reshape(512, 512)
    wood = mix((0.36, 0.335, 0.30), (0.53, 0.50, 0.455), np.clip(broad * 1.6 - 0.3, 0, 1))
    save("glade-wood.png", wood * np.clip(0.25 + 1.5 * grain, 0.25, 1.15)[..., None])


def build(folder):
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    ground(folder)
    grass(folder, "turf", 760, 0.070, 0.0030, 0)
    grass(folder, "sward", 380, 0.42, 0.0045, 0, seed=2)
    spruce(folder, "spruce", 3)
    spruce(folder, "spruce_young", 8, 6.0)
    snag(folder)
    paint(folder)
