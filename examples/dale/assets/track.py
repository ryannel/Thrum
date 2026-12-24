"""Paint track.map.png: where the track runs, white on black, two metres a pixel.

Run it after changing `middle` in src/rules.rs: python3 examples/dale/assets/track.py
"""
import math
import pathlib
import struct
import zlib

SIDE, ACROSS = 512, 1024.0


def middle(z: float) -> float:
    return math.sin(z / 700 * math.tau) * 60 + math.sin(z / 310 * math.tau) * 18


def noise(x: float, z: float) -> float:
    return math.sin(x * 0.31 + math.sin(z * 0.17) * 2) * math.cos(z * 0.23 + math.sin(x * 0.13) * 2)


def grey(column: int, row: int) -> int:
    x, z = ((at + 0.5) / SIDE * ACROSS - ACROSS / 2 for at in (column, row))
    slant = (middle(z + 1) - middle(z - 1)) / 2
    away = abs(x - middle(z)) / math.hypot(1, slant)
    wide = 3.6 + 0.8 * noise(x, z) + 0.9 * math.sin(z / 37)
    return round(255 * min(1, max(0, (wide + 1.6 - away) / 3.2)))


def chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


rows = b"".join(b"\0" + bytes(grey(x, y) for x in range(SIDE)) for y in range(SIDE))
header = struct.pack(">IIBBBBB", SIDE, SIDE, 8, 0, 0, 0, 0)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")
pathlib.Path(__file__).with_name("track.map.png").write_bytes(png)
