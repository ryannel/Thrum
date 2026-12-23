#!/usr/bin/env python3
"""Make the starter's meshes: a ruined wall with a doorway, paving, earth, a lamp and a copper pot.

Standard library only. Run it to rewrite `assets/meshes/*.gltf`; the same source gives the same
bytes. `rock.gltf` is not made here: see README.md for where it came from.
"""

import json
import math
import random
import struct
from pathlib import Path

MESHES = Path(__file__).resolve().parent / "assets" / "meshes"


class Mesh:
    """Triangles with a normal at each vertex, wound counter-clockwise seen from outside."""

    def __init__(self):
        self.positions, self.normals, self.indices = [], [], []

    def vertex(self, position, normal):
        self.positions.append(position)
        self.normals.append(normal)
        return len(self.positions) - 1

    def triangle(self, a, b, c):
        p, q, r = (self.positions[i] for i in (a, b, c))
        u, v = [q[i] - p[i] for i in range(3)], [r[i] - p[i] for i in range(3)]
        face = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
        out = [sum(self.normals[i][k] for i in (a, b, c)) for k in range(3)]
        self.indices += (a, b, c) if sum(x * y for x, y in zip(face, out)) >= 0 else (a, c, b)

    def quad(self, a, b, c, d):
        self.triangle(a, b, c)
        self.triangle(a, c, d)

    def block(self, low, high, bevel):
        """A box from `low` to `high` whose bevelled edges catch the light."""
        at = {}
        for corner in range(8):
            side = [(corner >> axis) & 1 for axis in range(3)]
            for axis in range(3):
                position = [
                    (high if side[k] else low)[k]
                    + (0 if k == axis else (-bevel if side[k] else bevel))
                    for k in range(3)
                ]
                normal = [0.0, 0.0, 0.0]
                normal[axis] = 1.0 if side[axis] else -1.0
                at[corner, axis] = self.vertex(position, normal)
        for axis in range(3):
            u, v = 1 << (axis + 1) % 3, 1 << (axis + 2) % 3
            for side in (0, 1 << axis):
                self.quad(*(at[side | c, axis] for c in (0, u, u | v, v)))
            for c in (0, u, v, u | v):  # the four edges along `axis`
                a, b = (axis + 1) % 3, (axis + 2) % 3
                self.quad(at[c, a], at[c | 1 << axis, a], at[c | 1 << axis, b], at[c, b])
        for corner in range(8):
            self.triangle(at[corner, 0], at[corner, 1], at[corner, 2])

    def turned(self, profile, sides=48, centre=(0.0, 0.0, 0.0)):
        """Turn (radius, height) points about a vertical axis, smooth except at repeated points."""
        rings = []
        for i, (radius, height) in enumerate(profile):
            before = profile[i - 1] if i and profile[i - 1] != profile[i] else profile[i]
            after = profile[i + 1] if i + 1 < len(profile) and profile[i + 1] != profile[i] else profile[i]
            dr, dh = after[0] - before[0], after[1] - before[1]
            length = math.hypot(dr, dh) or 1.0
            ring = []
            for k in range(sides):
                s, c = math.sin(math.tau * k / sides), math.cos(math.tau * k / sides)
                ring.append(self.vertex(
                    (centre[0] + radius * c, centre[1] + height, centre[2] + radius * s),
                    (c * dh / length, -dr / length, s * dh / length),
                ))
            rings.append(ring)
        for (low, high), points in zip(zip(rings, rings[1:]), zip(profile, profile[1:])):
            if points[0] != points[1]:
                for k in range(sides):
                    n = (k + 1) % sides
                    self.quad(low[k], low[n], high[n], high[k])

    def save(self, name):
        flat = [struct.pack("<3f", *p) for p in self.positions]
        flat += [struct.pack("<3f", *n) for n in self.normals]
        count, points = len(self.positions), 12 * len(self.positions)
        data = b"".join(flat) + struct.pack(f"<{len(self.indices)}I", *self.indices)
        low = [min(p[k] for p in self.positions) for k in range(3)]
        high = [max(p[k] for p in self.positions) for k in range(3)]
        document = {
            "asset": {"version": "2.0", "generator": "examples/starter/generate.py"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0, "name": name}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2}]}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": count, "type": "VEC3", "min": low, "max": high},
                {"bufferView": 1, "componentType": 5126, "count": count, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5125, "count": len(self.indices), "type": "SCALAR"},
            ],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": points},
                {"buffer": 0, "byteOffset": points, "byteLength": points},
                {"buffer": 0, "byteOffset": 2 * points, "byteLength": 4 * len(self.indices)},
            ],
            "buffers": [{"uri": f"{name}.bin", "byteLength": len(data)}],
        }
        (MESHES / f"{name}.bin").write_bytes(data)
        (MESHES / f"{name}.gltf").write_text(json.dumps(document, indent=1) + "\n")


COURSE = 0.3
DOOR = (0.35, 1.5, 2.1)  # from, to, height


def wall():
    """Courses of rough stone: a long wall with a doorway, broken at its end, and a return."""
    rng, mesh = random.Random(7), Mesh()

    def course(row, start, end, across, along_x):
        at = start
        while at < end - 0.02:
            length = min(rng.uniform(0.34, 0.78), end - at)
            if end - at - length < 0.2:
                length = end - at
            back, face = across[0], across[1] + rng.uniform(-0.012, 0.02)
            low = [at + 0.006, row * COURSE + 0.005, back]
            high = [at + length - 0.006, (row + 1) * COURSE - 0.005, face]
            if not along_x:
                low, high = [back, low[1], low[0]], [face, high[1], high[0]]
            mesh.block(low, high, 0.018)
            at += length

    for row in range(9):
        top = (row + 1) * COURSE
        right = 3.4 - max(0, row - 3) * 0.32 - rng.uniform(0, 0.2)
        spans = [(-3.2, right)]
        if top <= DOOR[2]:
            spans = [(-3.2, DOOR[0]), (DOOR[1], right)]
        elif top <= DOOR[2] + COURSE + 0.01:  # one long lintel over the doorway
            mesh.block([DOOR[0] - 0.3, row * COURSE + 0.005, -1.83], [DOOR[1] + 0.3, top - 0.005, -1.35], 0.03)
            spans = [(-3.2, DOOR[0] - 0.3), (DOOR[1] + 0.3, right)]
        for start, end in spans:
            course(row, start, end, (-1.82, -1.4), True)
        if row < 7:
            course(row, -1.36, 1.9 - max(0, row - 2) * 0.5 - rng.uniform(0, 0.2), (-3.2, -2.78), False)
    mesh.save("wall")


def paving():
    """Uneven flags leading through the doorway, set into the earth."""
    rng, mesh = random.Random(3), Mesh()
    z = -3.6
    while z < 3.4:
        depth, x = rng.uniform(0.5, 0.8), -0.15 + rng.uniform(-0.25, 0.1)
        end = 1.95 + rng.uniform(-0.1, 0.35)
        while x < end:
            width = rng.uniform(0.5, 0.95)
            top = rng.uniform(0.05, 0.075)
            inside = -1.9 < z + depth and z < -1.3
            if not inside or (x > DOOR[0] - 0.1 and x + width < DOOR[1] + 0.35):
                mesh.block([x, -0.1, z], [x + width - 0.03, top, z + depth - 0.03], 0.015)
            x += width
        z += depth
    mesh.save("paving")


def earth():
    """A patch of gently uneven earth that settles to the flat ground at its edge."""
    mesh, half, steps = Mesh(), 14.0, 56

    def height(x, z):
        edge = min(1.0, max(0.0, (half - max(abs(x), abs(z))) / 5.0))
        bumps = (
            0.030 * math.sin(1.1 * x + 0.6 * z)
            + 0.024 * math.sin(2.3 * z - 0.9 * x + 1.0)
            + 0.013 * math.sin(4.1 * x + 1.7) * math.sin(3.7 * z)
        )
        return edge * edge * (3 - 2 * edge) * max(0.0, 0.02 + 0.42 * bumps) + 0.002

    rows = []
    for j in range(steps + 1):
        for i in range(steps + 1):
            x, z = (2 * half * k / steps - half for k in (i, j))
            e = 0.05
            slope = (height(x + e, z) - height(x - e, z)) / (2 * e), (height(x, z + e) - height(x, z - e)) / (2 * e)
            length = math.sqrt(slope[0] ** 2 + slope[1] ** 2 + 1)
            rows.append(mesh.vertex((x, height(x, z), z), (-slope[0] / length, 1 / length, -slope[1] / length)))
    for j in range(steps):
        for i in range(steps):
            a = rows[j * (steps + 1) + i]
            mesh.quad(a, a + 1, a + steps + 2, a + steps + 1)
    mesh.save("earth")


def lamp():
    """An iron lantern on a bracket, and the glass that lights it. The bracket meets the wall at -Z."""
    iron = Mesh()
    iron.block([-0.05, -0.14, -0.36], [0.05, 0.42, -0.33], 0.008)
    iron.block([-0.014, 0.33, -0.34], [0.014, 0.36, 0.02], 0.005)
    iron.block([-0.012, 0.22, -0.012], [0.012, 0.35, 0.012], 0.004)
    iron.turned([(0.0, 0.25), (0.03, 0.245), (0.05, 0.22), (0.05, 0.22), (0.125, 0.165), (0.125, 0.165), (0.125, 0.15), (0.125, 0.15), (0.0, 0.15)], 6)
    iron.turned([(0.0, -0.13), (0.0, -0.13), (0.1, -0.13), (0.1, -0.13), (0.1, -0.105), (0.1, -0.105), (0.0, -0.105)], 6)
    for k in range(6):
        s, c = math.sin(math.tau * k / 6), math.cos(math.tau * k / 6)
        iron.block([0.092 * c - 0.006, -0.11, 0.092 * s - 0.006], [0.092 * c + 0.006, 0.155, 0.092 * s + 0.006], 0.002)
    iron.save("lamp")
    glass = Mesh()
    glass.turned([(0.0, -0.1), (0.0, -0.1), (0.055, -0.1), (0.07, -0.05), (0.07, 0.05), (0.05, 0.12), (0.0, 0.135)], 24)
    glass.save("lamp-glass")


def pot():
    """A copper pot with a rolled rim."""
    outside = [(0.0, 0.0), (0.0, 0.0), (0.2, 0.0), (0.24, 0.02), (0.31, 0.11), (0.345, 0.23), (0.34, 0.34), (0.3, 0.45), (0.245, 0.52), (0.225, 0.56), (0.235, 0.6)]
    rim = [(0.265 + 0.02 * math.cos(a), 0.625 + 0.02 * math.sin(a)) for a in (math.radians(d) for d in range(-120, 181, 30))]
    inside = [(0.215, 0.58), (0.2, 0.55), (0.0, 0.5)]
    # Follow the body through more points, so its highlight stays round.
    body = []
    for a, b in zip(outside, outside[1:]):
        body += [a] + ([((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)] if a != b else [])
    mesh = Mesh()
    mesh.turned(body + [outside[-1]] + rim + inside, 72)
    mesh.save("pot")


if __name__ == "__main__":
    for make in (wall, paving, earth, lamp, pot):
        make()
