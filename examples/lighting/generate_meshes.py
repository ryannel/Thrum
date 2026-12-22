"""Generate the lighting example's boxes and ground with the standard library.

Each box sits on its own base (y = 0) and is centred in x and z. A placement
scales uniformly, so each wall size is a mesh of its own.
"""

import json
import math
from pathlib import Path
import struct

# name: (width x, height y, depth z) in metres.
BOXES = {
    "west-wall": (0.4, 3.6, 24.4),
    "east-wall": (0.4, 3.0, 9.0),
    "room-side": (0.4, 3.0, 6.0),
    "room-back": (8.8, 3.0, 0.4),
    "door-side": (3.4, 3.0, 0.2),
    "lintel": (1.2, 0.8, 0.2),
    "roof": (8.8, 0.2, 8.6),
    "crate": (0.8, 0.8, 0.8),
    "stem": (0.045, 1.45, 0.045),
    "cloth-post": (0.06, 2.15, 0.06),
    "cloth-bar": (1.36, 0.06, 0.06),
    "lamp-post": (0.12, 2.42, 0.12),
    "post": (0.28, 2.1, 0.28),
    "polished-floor": (7.8, 0.015, 5.8),
    "plinth": (0.8, 0.45, 0.8),
}


def box(name, size):
    x, y, z = size[0] / 2, size[1], size[2] / 2
    faces = [
        ((0, 0, 1), [(-x, 0, z), (x, 0, z), (x, y, z), (-x, y, z)]),
        ((0, 0, -1), [(x, 0, -z), (-x, 0, -z), (-x, y, -z), (x, y, -z)]),
        ((1, 0, 0), [(x, 0, z), (x, 0, -z), (x, y, -z), (x, y, z)]),
        ((-1, 0, 0), [(-x, 0, -z), (-x, 0, z), (-x, y, z), (-x, y, -z)]),
        ((0, 1, 0), [(-x, y, z), (x, y, z), (x, y, -z), (-x, y, -z)]),
        ((0, -1, 0), [(-x, 0, -z), (x, 0, -z), (x, 0, z), (-x, 0, z)]),
    ]
    positions = [point for _, corners in faces for point in corners]
    normals = [normal for normal, corners in faces for _ in corners]
    uvs = [(0, 0), (1, 0), (1, 1), (0, 1)] * len(faces)
    indices = [4 * i + j for i in range(len(faces)) for j in [0, 1, 2, 0, 2, 3]]
    write(name, positions, normals, uvs, indices)


def _normalize(v):
    length = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    if length < 1e-12:
        return (0.0, 0.0, 1.0)
    return (v[0] / length, v[1] / length, v[2] / length)


def _double_sided_grid(nx, ny, surface_fn, half_thickness=0.002):
    """Build a thin double-sided sheet from surface_fn(u, v) -> (x, y, z) with smooth normals."""
    pts = [[surface_fn(ix / nx, iy / ny) for ix in range(nx + 1)] for iy in range(ny + 1)]
    nrm = []
    for iy in range(ny + 1):
        row = []
        for ix in range(nx + 1):
            p0 = pts[iy][max(ix - 1, 0)]
            p1 = pts[iy][min(ix + 1, nx)]
            q0 = pts[max(iy - 1, 0)][ix]
            q1 = pts[min(iy + 1, ny)][ix]
            du = (p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2])
            dv = (q1[0] - q0[0], q1[1] - q0[1], q1[2] - q0[2])
            cross = (
                du[1] * dv[2] - du[2] * dv[1],
                du[2] * dv[0] - du[0] * dv[2],
                du[0] * dv[1] - du[1] * dv[0],
            )
            row.append(_normalize(cross))
        nrm.append(row)

    positions, normals, uvs, indices = [], [], [], []
    # Front side (+normal)
    for iy in range(ny + 1):
        for ix in range(nx + 1):
            p = pts[iy][ix]
            n = nrm[iy][ix]
            positions.append((p[0] + n[0] * half_thickness, p[1] + n[1] * half_thickness, p[2] + n[2] * half_thickness))
            normals.append(n)
            uvs.append((ix / nx, iy / ny))
    stride = nx + 1
    for iy in range(ny):
        for ix in range(nx):
            a = iy * stride + ix
            b = a + 1
            c = a + stride + 1
            d = a + stride
            indices.extend([a, b, c, a, c, d])
    # Back side (-normal, reversed winding)
    base = len(positions)
    for iy in range(ny + 1):
        for ix in range(nx + 1):
            p = pts[iy][ix]
            n = nrm[iy][ix]
            positions.append((p[0] - n[0] * half_thickness, p[1] - n[1] * half_thickness, p[2] - n[2] * half_thickness))
            normals.append((-n[0], -n[1], -n[2]))
            uvs.append((ix / nx, iy / ny))
    for iy in range(ny):
        for ix in range(nx):
            a = base + iy * stride + ix
            b = a + 1
            c = a + stride + 1
            d = a + stride
            indices.extend([a, c, b, a, d, c])
    return positions, normals, uvs, indices


def leaf_card():
    """Organic pointed-oval leaf blade (~0.44 m wide x 0.78 m tall) with subtle midrib arch."""
    def surface(u, v):
        # Taper smoothly to a stem base (v=0) and pointed tip (v=1).
        width = 0.22 * math.sin(math.pi * v) ** 0.72 * (1.0 - 0.15 * v)
        s = 2.0 * u - 1.0  # -1..1 across leaf width
        x = s * width
        y = v * 0.78
        # Gentle arch along the length + subtle V-cup across the midrib.
        z = 0.05 * math.sin(math.pi * v) - 0.025 * abs(s) * math.sin(math.pi * v)
        return (x, y, z)
    write("leaf-card", *_double_sided_grid(8, 12, surface, half_thickness=0.002))


def cloth_panel():
    """Draped cloth panel (~1.12 m wide x 1.78 m tall) with natural vertical fabric folds."""
    def surface(u, v):
        x = (u - 0.5) * 1.12
        y = 0.28 + v * 1.78
        # Vertical drapery folds that relax near the top rod (v=1) and drape freely below.
        drape = 1.0 - 0.65 * v * v
        z = drape * (0.045 * math.sin(u * math.pi * 4.5) + 0.018 * math.cos(u * math.pi * 9.0 + 0.4))
        return (x, y, z)
    write("cloth-panel", *_double_sided_grid(20, 14, surface, half_thickness=0.002))


def leaf_cluster():
    """A spray of 200 double-sided diamond leaf cards for WP3.5's 20,000-card stand."""
    positions, normals, uvs, indices = [], [], [], []
    # Deterministic golden-angle distribution in a ~1.4 m x 1.4 m x 0.9 m canopy cluster.
    golden = 2.399963229728653
    for i in range(200):
        t = (i + 0.5) / 200.0
        angle = i * golden
        radius = 0.72 * math.sqrt(t)
        cx = radius * math.cos(angle)
        cy = 0.2 + 1.35 * ((i * 37 % 200) / 200.0)
        cz = 0.45 * math.sin(angle * 1.7 + t * 5.0)
        yaw = (i * 1.17) % (2.0 * math.pi)
        pitch = -0.45 + 0.9 * ((i * 53 % 200) / 200.0)
        cyw, syw = math.cos(yaw), math.sin(yaw)
        cpt, spt = math.cos(pitch), math.sin(pitch)
        # Local basis: right (u), up (v), normal (n)
        ux, uy, uz = cyw, 0.0, -syw
        vx, vy, vz = syw * spt, cpt, cyw * spt
        nx, ny, nz = syw * cpt, -spt, cyw * cpt
        w, h = 0.085, 0.145
        # 4 diamond corners: base, right, tip, left
        local = [(0.0, 0.0), (w, h * 0.45), (0.0, h), (-w, h * 0.45)]
        for side in (1.0, -1.0):
            base_idx = len(positions)
            off = side * 0.001
            sn = (nx * side, ny * side, nz * side)
            for lx, ly in local:
                px = cx + ux * lx + vx * ly + nx * off
                py = cy + uy * lx + vy * ly + ny * off
                pz = cz + uz * lx + vz * ly + nz * off
                positions.append((px, py, pz))
                normals.append(sn)
            uvs.extend([(0.5, 0.0), (1.0, 0.45), (0.5, 1.0), (0.0, 0.45)])
            if side > 0.0:
                indices.extend([base_idx, base_idx + 1, base_idx + 2, base_idx, base_idx + 2, base_idx + 3])
            else:
                indices.extend([base_idx, base_idx + 2, base_idx + 1, base_idx, base_idx + 3, base_idx + 2])
    write("leaf-cluster", positions, normals, uvs, indices)


def sphere(name, radius=0.45, rings=20, sectors=32):
    positions, normals, uvs, indices = [], [], [], []
    for r in range(rings + 1):
        v = r / rings
        theta = v * math.pi
        sin_t, cos_t = math.sin(theta), math.cos(theta)
        for s in range(sectors + 1):
            u = s / sectors
            phi = u * 2.0 * math.pi
            nx = sin_t * math.cos(phi)
            ny = cos_t
            nz = sin_t * math.sin(phi)
            positions.append((nx * radius, ny * radius + radius, nz * radius))
            normals.append((nx, ny, nz))
            uvs.append((u, v))
    stride = sectors + 1
    for r in range(rings):
        for s in range(sectors):
            a = r * stride + s
            b = a + 1
            c = (r + 1) * stride + s
            d = c + 1
            if r != 0:
                indices.extend([a, b, c])
            if r != rings - 1:
                indices.extend([b, d, c])
    write(name, positions, normals, uvs, indices)


def main():
    for name, size in BOXES.items():
        box(name, size)
    leaf_card()
    cloth_panel()
    leaf_cluster()
    sphere("metal-sphere")
    write("ground", [(-400, 0, 400), (400, 0, 400), (400, 0, -400), (-400, 0, -400)],
          [(0, 1, 0)] * 4, [(0, 0), (1, 0), (1, 1), (0, 1)], [0, 1, 2, 0, 2, 3])


def write(name, positions, normals, uvs, indices):
    binary = bytearray()
    views = []
    accessors = []
    for rows, fmt, kind, component, target in [
        (positions, "3f", "VEC3", 5126, 34962),
        (normals, "3f", "VEC3", 5126, 34962),
        (uvs, "2f", "VEC2", 5126, 34962),
        ([(i,) for i in indices], "H", "SCALAR", 5123, 34963),
    ]:
        data = b"".join(struct.pack("<" + fmt, *row) for row in rows)
        accessors.append(dict(bufferView=len(views), componentType=component, count=len(rows), type=kind))
        views.append(dict(buffer=0, byteOffset=len(binary), byteLength=len(data), target=target))
        binary.extend(data)
    accessors[0].update(min=[min(axis) for axis in zip(*positions)],
                        max=[max(axis) for axis in zip(*positions)])
    gltf = dict(
        asset=dict(version="2.0", generator="lighting example mesh recipe"),
        scene=0, scenes=[dict(nodes=[0])], nodes=[dict(mesh=0, name=name)],
        meshes=[dict(primitives=[dict(attributes=dict(POSITION=0, NORMAL=1, TEXCOORD_0=2), indices=3)])],
        buffers=[dict(uri=f"{name}.bin", byteLength=len(binary))],
        bufferViews=views, accessors=accessors,
    )
    output = Path(__file__).parent / "assets" / "meshes"
    output.mkdir(parents=True, exist_ok=True)
    (output / f"{name}.bin").write_bytes(binary)
    (output / f"{name}.gltf").write_text(json.dumps(gltf, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
