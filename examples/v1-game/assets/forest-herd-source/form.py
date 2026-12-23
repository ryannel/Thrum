"""A solid form as a distance field: tubes, lofts and ellipsoids that flow into one another, muscles
and hollows raised on their surface, and the mesh of the result. Plain numpy, so every build is alike."""
import math

import numpy as np


class Field:
    """A field over a box, below zero inside. It is symmetric in Z, so only `z >= -pad` is held."""

    def __init__(self, low, high, cell):
        self.cell = cell
        self.low = np.array(low, float)
        self.shape = tuple(int(math.ceil((h - l) / cell)) + 1 for l, h in zip(low, high))
        self.f = np.full(self.shape, 0.2, np.float32)

    def _window(self, low, high):
        a = np.maximum(np.floor((np.array(low) - self.low) / self.cell).astype(int), 0)
        b = np.minimum(np.ceil((np.array(high) - self.low) / self.cell).astype(int) + 1, self.shape)
        if (b <= a).any():
            return None, None
        axes = [self.low[k] + self.cell * np.arange(a[k], b[k], dtype=np.float32) for k in range(3)]
        return tuple(slice(p, q) for p, q in zip(a, b)), np.meshgrid(*axes, indexing="ij", sparse=True)

    def _join(self, at, d, flow):
        """A union that flows over a `flow`-wide band where the two forms meet."""
        old = self.f[at]
        h = np.maximum(flow - np.abs(old - d), 0) / flow
        self.f[at] = np.minimum(old, d) - h * h * flow / 4

    def tube(self, rows, flow, squash=None):
        """An elliptical tube through rows of x, y, z, radius in the animal's long plane, radius to the side."""
        rows = np.array(rows, float)
        most = rows[:, 3:].max() + flow + 0.012
        at, grid = self._window(rows[:, :3].min(0) - most, rows[:, :3].max(0) + most)
        if at is None:
            return
        x, y, z = grid
        best = None
        for a, b in zip(rows, rows[1:]):
            d = b[:2] - a[:2]
            long = max(float(d @ d), 1e-12)
            t = ((x - a[0]) * d[0] + (y - a[1]) * d[1]) / long
            t = np.clip(t, 0, 1)
            px, py = x - (a[0] + t * d[0]), y - (a[1] + t * d[1])
            pz = z - (a[2] + t * (b[2] - a[2]))
            r, w = a[3] + t * (b[3] - a[3]), a[4] + t * (b[4] - a[4])
            flat = px * px + py * py
            q = np.sqrt(flat / (r * r) + pz * pz / (w * w))
            g = np.sqrt(flat / r ** 4 + pz * pz / w ** 4)
            f = np.where(q > 1e-4, q * (q - 1) / np.maximum(g, 1e-6), -np.minimum(r, w))
            best = f if best is None else np.minimum(best, f)
        self._join(at, best.astype(np.float32), flow)

    def ellipsoid(self, centre, radii, turn, flow):
        most = max(radii) + flow + 0.012
        at, (x, y, z) = self._window(np.array(centre) - most, np.array(centre) + most)
        c, s = math.cos(turn), math.sin(turn)
        dx, dy, dz = x - centre[0], y - centre[1], z - centre[2]
        u, v = (c * dx + s * dy), (c * dy - s * dx)
        q = np.sqrt((u / radii[0]) ** 2 + (v / radii[1]) ** 2 + (dz / radii[2]) ** 2)
        g = np.sqrt((u / radii[0] ** 2) ** 2 + (v / radii[1] ** 2) ** 2 + (dz / radii[2] ** 2) ** 2)
        self._join(at, np.where(q > 1e-4, q * (q - 1) / np.maximum(g, 1e-6), -min(radii)).astype(np.float32), flow)

    def loft(self, rows, section, flow):
        """A trunk along X: rows of x, middle height, half height, half width. `section(x, up)` narrows
        the width at a height `up` from -1 to 1."""
        rows = np.array(rows, float)
        x, y, z = (np.float32(self.low[k]) + self.cell * np.arange(self.shape[k], dtype=np.float32) for k in range(3))
        m, r, w = (np.interp(x, rows[:, 0], rows[:, k])[:, None, None] for k in (1, 2, 3))
        x, y, z = x[:, None, None], y[None, :, None], z[None, None, :]
        up = np.clip((y - m) / r, -1, 1)
        w = w * section(x, up)
        beyond = np.maximum(np.maximum(rows[0, 0] - x, x - rows[-1, 0]), 0)
        q = np.sqrt(((y - m) / r) ** 2 + (z / w) ** 2)
        g = np.sqrt(((y - m) / r ** 2) ** 2 + (z / w ** 2) ** 2)
        d = np.where(q > 1e-4, q * (q - 1) / np.maximum(g, 1e-6), -np.minimum(r, w)) + 1.2 * beyond
        self._join((slice(None),) * 3, d.astype(np.float32), flow)

    def raise_(self, a, b, width, height, z=(0.02, 0.5)):
        """Raise the surface by `height` metres (or sink it, below zero) along the line `a` to `b` in the
        animal's long plane, over a band about `width` either side, where Z lies in `z`."""
        most = 2.6 * width
        at, grid = self._window((min(a[0], b[0]) - most, min(a[1], b[1]) - most, self.low[2]),
                                (max(a[0], b[0]) + most, max(a[1], b[1]) + most, 1.0))
        x, y, zz = grid
        d = (b[0] - a[0], b[1] - a[1])
        t = np.clip(((x - a[0]) * d[0] + (y - a[1]) * d[1]) / max(d[0] ** 2 + d[1] ** 2, 1e-12), 0, 1)
        away = (x - a[0] - t * d[0]) ** 2 + (y - a[1] - t * d[1]) ** 2
        near = np.clip((np.abs(zz) - z[0]) / 0.02, 0, 1) * np.clip((z[1] - np.abs(zz)) / 0.02, 0, 1)
        self.f[at] -= (height * np.exp(-away / (width * width)) * near).astype(np.float32)

    def sink(self, centre, radii, depth):
        """Press a soft hollow of `depth` round a point (raise it, below zero)."""
        c, r = np.array(centre, float), np.array(radii, float)
        at, (x, y, z) = self._window(c - 2.6 * r, c + 2.6 * r)
        self.f[at] += (depth * np.exp(-((x - c[0]) / r[0]) ** 2 - ((y - c[1]) / r[1]) ** 2
                                      - ((z - c[2]) / r[2]) ** 2)).astype(np.float32)

    def bend(self):
        """How far the surface curves outwards at each cell, over two scales: ridges above zero, folds below."""
        def soft(f, n):
            for _ in range(n):
                for axis in range(3):
                    f = 0.25 * np.roll(f, 1, axis) + 0.5 * f + 0.25 * np.roll(f, -1, axis)
            return f
        near = np.clip(self.f, -0.05, 0.05)
        fine = soft(near, 2)
        wide = soft(near, 14)
        return wide - fine

    def sample(self, volume, points):
        """`volume` at points either side of the animal's middle, between cells."""
        p = np.stack([points[:, 0], points[:, 1], np.abs(points[:, 2])], 1)
        q = np.clip((p - self.low) / self.cell, 0, np.array(self.shape) - 1.001)
        i = q.astype(int)
        t = q - i
        out = np.zeros(len(p))
        for corner in range(8):
            o = np.array([corner & 1, corner >> 1 & 1, corner >> 2 & 1])
            j = i + o
            out += volume[j[:, 0], j[:, 1], j[:, 2]] * np.prod(np.where(o, t, 1 - t), axis=1)
        return out

    def normals(self, points):
        e = 0.8 * self.cell
        n = np.stack([self.sample(self.f, points + e * a) - self.sample(self.f, points - e * a) for a in np.eye(3)], 1)
        return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)

    def mesh(self):
        """Vertices and quads of the zero surface, both sides: one vertex to each cell it crosses."""
        pad = int(round(-self.low[2] / self.cell))
        half = self.f[:, :, pad:]
        f = np.concatenate([half[:, :, :0:-1], half], 2)
        inside = f < 0
        n = tuple(s - 1 for s in f.shape)
        corner = [(a, b, c) for a in (0, 1) for b in (0, 1) for c in (0, 1)]
        cut = lambda v, o: v[o[0]:o[0] + n[0], o[1]:o[1] + n[1], o[2]:o[2] + n[2]]
        count = sum(cut(inside, o).astype(np.int8) for o in corner)
        cells = np.argwhere((count > 0) & (count < 8))
        total, hits = np.zeros((len(cells), 3)), np.zeros(len(cells))
        for i, a in enumerate(corner):
            for b in corner[i + 1:]:
                if sum(p != q for p, q in zip(a, b)) != 1:
                    continue
                fa, fb = (f[tuple((cells + o).T)] for o in (a, b))
                on = (fa < 0) != (fb < 0)
                t = np.where(on, fa / np.where(on, fa - fb, 1), 0)[:, None]
                total += np.where(on[:, None], np.array(a) + t * (np.array(b) - np.array(a)), 0)
                hits += on
        points = cells + total / hits[:, None]
        origin = np.array([self.low[0], self.low[1], -(half.shape[2] - 1) * self.cell])
        name = np.full(n, -1, np.int64)
        name[tuple(cells.T)] = np.arange(len(cells))
        quads = []
        for axis in range(3):
            u, v = (axis + 1) % 3, (axis + 2) % 3
            one = [slice(None)] * 3
            two = [slice(None)] * 3
            one[axis], two[axis] = slice(0, -1), slice(1, None)
            a, b = inside[tuple(one)], inside[tuple(two)]
            for way, crossing in ((1, a & ~b), (0, ~a & b)):
                e = np.argwhere(crossing)
                e = e[(e[:, u] > 0) & (e[:, v] > 0) & (e[:, u] < n[u]) & (e[:, v] < n[v]) & (e[:, axis] < n[axis])]
                ring = []
                for du, dv in ((1, 1), (0, 1), (0, 0), (1, 0)):
                    c = e.copy()
                    c[:, u] -= du
                    c[:, v] -= dv
                    ring.append(name[tuple(c.T)])
                ring = np.stack(ring, 1)
                quads.append(ring if way else ring[:, ::-1])
        return origin + points * self.cell, np.concatenate(quads)
