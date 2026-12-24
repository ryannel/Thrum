#!/usr/bin/env python3
"""Draw assets/marks/marks.png: a bullet hole. Run it in examples/gunsmoke."""

import math
import random
import struct
import zlib

SIZE = 64


def hole(x, y, wobble):
    r = math.hypot(x, y)
    turn = math.atan2(y, x)
    edge = 0.3 + 0.07 * wobble(turn, 9) + 0.04 * wobble(turn, 23)
    chip = 0.62 + 0.25 * wobble(turn, 7) + 0.1 * wobble(turn, 17)
    if r < edge:
        return (14, 12, 11, 255)
    if r < chip:
        shade = 105 + int(70 * (r - edge) / max(chip - edge, 0.01))
        cover = min(1.0, (chip - r) / 0.12)
        return (shade, shade - 4, shade - 9, int(235 * cover))
    return (0, 0, 0, 0)


def ragged(seed):
    rng = random.Random(seed)
    steps = [rng.uniform(-1, 1) for _ in range(256)]

    def at(turn, count):
        place = (turn / math.tau % 1.0) * count
        one = int(place) % count
        part = place - int(place)
        part = part * part * (3 - 2 * part)
        return steps[one + count] * (1 - part) + steps[(one + 1) % count + count] * part

    return at


def main():
    rows = []
    wobble = ragged(3)
    for y in range(SIZE):
        row = bytearray([0])
        for x in range(SIZE):
            place = [2 * (axis + 0.5) / SIZE - 1 for axis in (x, y)]
            row += bytes(hole(*place, wobble))
        rows.append(bytes(row))

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    head = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    with open("assets/marks/marks.png", "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head))
        file.write(chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b""))


if __name__ == "__main__":
    main()
