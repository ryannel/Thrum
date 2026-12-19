"""Write the grove rock's ordinary greyscale occlusion map, textures/rock_ao.linear.png.

R = G = B = ao, with ao in 0.45-1.0: smooth value noise with darker creases, deterministic.
Run: python3 examples/contact-grove/source/generate_occlusion.py
"""

import math
import pathlib
import struct
import zlib

SIZE = 256


def lattice(x: int, y: int, seed: int) -> float:
    h = (x * 374761393 + y * 668265263 + seed * 2147483647) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFFFFFF
    return (h ^ (h >> 16)) / 0xFFFFFFFF


def noise(u: float, v: float, cells: int, seed: int) -> float:
    x, y = u * cells, v * cells
    x0, y0 = int(math.floor(x)), int(math.floor(y))
    fx, fy = x - x0, y - y0
    sx, sy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)

    def at(i: int, j: int) -> float:
        return lattice((x0 + i) % cells, (y0 + j) % cells, seed)

    top = at(0, 0) + (at(1, 0) - at(0, 0)) * sx
    bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * sx
    return top + (bottom - top) * sy


def occlusion(u: float, v: float) -> float:
    broad = noise(u, v, 4, 1) * 0.6 + noise(u, v, 8, 2) * 0.3 + noise(u, v, 16, 3) * 0.1
    # Creases: the low valleys of the broad noise.
    crease = max(0.0, 0.42 - broad) / 0.42
    return 1.0 - 0.55 * min(1.0, crease * 1.6) - 0.08 * (1.0 - noise(u, v, 32, 4))


def png(rows: list[bytes]) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    raw = b"".join(b"\x00" + row for row in rows)
    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def main() -> None:
    rows = []
    for y in range(SIZE):
        row = bytearray()
        for x in range(SIZE):
            value = round(255 * max(0.45, min(1.0, occlusion((x + 0.5) / SIZE, (y + 0.5) / SIZE))))
            row += bytes((value, value, value))
        rows.append(bytes(row))
    out = pathlib.Path(__file__).resolve().parent.parent / "assets/textures/rock_ao.linear.png"
    out.write_bytes(png(rows))
    print(f"wrote {out}")


if __name__ == "__main__":
    main()
