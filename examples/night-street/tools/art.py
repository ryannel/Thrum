"""Draw the night street kit game's sheets: original, simple pixel art. Usage: python3 art.py ASSETS_DIR"""
import math, struct, sys, zlib
from pathlib import Path


def png(path, w, h, px):
    raw = b"".join(b"\0" + bytes(c for p in px[y*w:(y+1)*w] for c in p) for y in range(h))
    def chunk(k, d):
        return struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d) & 0xffffffff)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


class Sheet:
    def __init__(self, cw, ch, n):
        self.cw, self.ch, self.w, self.h = cw, ch, cw * n, ch
        self.px = [(0, 0, 0, 0)] * (self.w * self.h)

    def put(self, cell, x, y, c):
        if 0 <= x < self.cw and 0 <= y < self.ch:
            self.px[y * self.w + cell * self.cw + x] = c if len(c) == 4 else c + (255,)

    def rect(self, cell, x0, y0, x1, y1, c):
        for y in range(y0, y1):
            for x in range(x0, x1):
                self.put(cell, x, y, c)

    def save(self, path):
        png(path, self.w, self.h, self.px)


def noise(x, y, seed):
    return ((x * 73856093) ^ (y * 19349663) ^ (seed * 83492791)) % 7


def street(root):
    # Tiles: cobbles under the street's top, the cobbled top, a house's bricks, a window,
    # a roof's slates and its ridge.
    s = Sheet(16, 16, 6)
    for y in range(16):
        for x in range(16):
            stone = (92, 88, 84) if noise(x // 4, y // 3, 1) > 2 else (104, 98, 90)
            s.put(0, x, y, (58, 54, 52) if (y % 4 == 3 or (x + 2 * (y // 4)) % 6 == 5) else stone)
    for y in range(16):
        for x in range(16):
            if y < 2:
                c = (150, 142, 128) if y == 0 else (122, 116, 106)
            else:
                stone = (110, 104, 96) if noise(x // 3, y // 3, 2) > 3 else (96, 92, 86)
                c = (60, 56, 52) if (y % 5 == 1 or (x + 3 * (y // 5)) % 5 == 4) else stone
            s.put(1, x, y, c)
    for y in range(16):
        for x in range(16):
            row = y // 4
            mortar = y % 4 == 3 or (x + 4 * (row % 2)) % 8 == 7
            brick = (128, 72, 54) if noise(x // 8 + row, row, 3) > 2 else (112, 62, 48)
            s.put(2, x, y, (72, 52, 46) if mortar else brick)
    s.rect(3, 0, 0, 16, 16, (72, 52, 46))
    s.rect(3, 2, 2, 14, 15, (52, 44, 40))
    s.rect(3, 3, 3, 13, 14, (40, 50, 72))
    s.rect(3, 7, 3, 9, 14, (52, 44, 40))
    s.rect(3, 3, 8, 13, 9, (52, 44, 40))
    for i in range(3):
        s.put(3, 4 + i, 4 + i, (78, 92, 120))
        s.put(3, 10 + i, 9 + i, (78, 92, 120))
    s.rect(3, 1, 14, 15, 16, (96, 90, 84))
    for y in range(16):
        for x in range(16):
            s.put(4, x, y, (54, 50, 70) if (y % 4 == 3 or (x + 3 * (y // 4)) % 6 == 0) else (76, 70, 96))
    for y in range(16):
        for x in range(16):
            if y >= 12 - abs(x - 7.5) * 0.0 and y >= 8:
                s.put(5, x, y, (54, 50, 70) if (y % 4 == 3 or (x + 3 * (y // 4)) % 6 == 0) else (76, 70, 96))
            elif y >= 6:
                s.put(5, x, y, (40, 36, 52))
    s.save(root / "street/street.png")
    (root / "street/street.sheet.ron").write_text("""Sheet(
    grid: (16, 16),
    unit: 16.0,
    tiles: {
        "cobbles": Tile(fill: 0, top: 1),
        "bricks": Tile(fill: 2),
        "window": Tile(fill: 3),
        "slates": Tile(fill: 4, top: 5),
    },
)
""")


def lamp(root):
    # A lamp post: an iron post on a base, an arm and a lantern whose glass is unlit.
    s = Sheet(16, 48, 1)
    iron, edge, glass = (46, 48, 56), (70, 72, 82), (92, 88, 74)
    s.rect(0, 5, 44, 11, 48, iron)
    s.rect(0, 6, 42, 10, 44, edge)
    s.rect(0, 7, 12, 9, 42, iron)
    s.rect(0, 8, 12, 9, 42, edge)
    s.rect(0, 5, 10, 11, 12, iron)
    s.rect(0, 4, 1, 12, 3, iron)
    s.rect(0, 6, 0, 10, 1, iron)
    s.rect(0, 4, 3, 5, 10, iron)
    s.rect(0, 11, 3, 12, 10, iron)
    s.rect(0, 5, 3, 11, 10, glass)
    s.rect(0, 7, 3, 9, 10, (80, 76, 64))
    s.save(root / "lamp/lamp.png")
    (root / "lamp/lamp.sheet.ron").write_text("""Sheet(
    grid: (16, 48),
    unit: 16.0,
    origin: BottomCenter,
    frames: ["post"],
)
""")


def glow(root):
    # Things that shine: a lamp's halo, its flame, the ember the figure carries and a star.
    s = Sheet(48, 48, 4)
    for y in range(48):
        for x in range(48):
            d = math.hypot(x - 23.5, y - 23.5) / 23.5
            if d < 1.0:
                a = (1.0 - d * d) ** 3
                s.put(0, x, y, (255, 196, 120, round(255 * a)))
    for y in range(48):
        for x in range(48):
            dx, dy = (x - 23.5) / 3.2, (y - 24.0) / 5.0
            if dy < 0:
                dx *= 1.0 + 0.6 * -dy
            d = dx * dx + dy * dy
            if d < 1.0:
                c = (255, 250, 220) if d < 0.3 else (255, 210, 110) if d < 0.65 else (240, 140, 50)
                s.put(1, x, y, c)
    for y in range(48):
        for x in range(48):
            d = math.hypot(x - 23.5, y - 23.5)
            if d < 1.6:
                s.put(2, x, y, (255, 240, 200))
            elif d < 2.6:
                s.put(2, x, y, (255, 150, 60))
            elif d < 3.4:
                s.put(2, x, y, (200, 70, 30, 160))
    for y in range(48):
        for x in range(48):
            d = math.hypot(x - 23.5, y - 23.5)
            if d < 1.0:
                s.put(3, x, y, (230, 236, 255))
            elif d < 1.5:
                s.put(3, x, y, (150, 160, 210, 150))
    s.save(root / "glow/glow.png")
    (root / "glow/glow.sheet.ron").write_text("""Sheet(
    grid: (48, 48),
    unit: 16.0,
    origin: Center,
    frames: ["halo", "flame", "ember", "star"],
)
""")


def halo(root):
    # A lamp's halo, drawn finely so it stays smooth when the camera comes close.
    s = Sheet(128, 128, 1)
    for y in range(128):
        for x in range(128):
            d = math.hypot(x - 63.5, y - 63.5) / 63.5
            if d < 1.0:
                a = (1.0 - d * d) ** 3
                s.put(0, x, y, (255, 196, 120, round(255 * a)))
    s.save(root / "halo/halo.png")
    (root / "halo/halo.sheet.ron").write_text("""Sheet(
    grid: (128, 128),
    unit: 48.0,
    origin: Center,
    frames: ["soft"],
)
""")


def figure(root):
    # A hooded walker: standing, two steps and a jump.
    s = Sheet(16, 24, 4)
    cloak, dark, face, boot = (70, 82, 110), (44, 52, 74), (222, 188, 156), (40, 34, 32)
    for cell in range(4):
        s.rect(cell, 5, 2, 11, 8, cloak)
        s.rect(cell, 6, 4, 10, 8, dark)
        s.rect(cell, 7, 5, 10, 8, face)
        s.put(cell, 9, 6, (30, 24, 24))
        s.rect(cell, 4, 8, 12, 18, cloak)
        s.rect(cell, 4, 15, 12, 18, dark)
        s.rect(cell, 11, 9, 13, 14, cloak)
        s.rect(cell, 12, 13, 14, 15, face)
    legs = {0: ((5, 7), (9, 11)), 1: ((3, 5), (10, 12)), 2: ((6, 8), (8, 10)), 3: ((4, 6), (9, 11))}
    for cell, pair in legs.items():
        for x0, x1 in pair:
            top = 18 if cell != 3 else 17
            s.rect(cell, x0, top, x1, 22 if cell != 3 else 20, dark)
            s.rect(cell, x0, 22 if cell != 3 else 20, x1 + 1, 24 if cell != 3 else 22, boot)
    s.save(root / "figure/figure.png")
    (root / "figure/figure.sheet.ron").write_text("""Sheet(
    grid: (16, 24),
    unit: 16.0,
    origin: Center,
    frames: ["stand", "stride", "pass", "jump"],
    clips: {
        "rest": Clip(frames: ["stand"], fps: 1.0),
        "walk": Clip(frames: ["stride", "pass"], fps: 6.0),
        "air": Clip(frames: ["jump"], fps: 1.0),
    },
)
""")


def tower(root):
    # A watchtower whose lamp room throws the beam, and a bolt of lightning.
    s = Sheet(32, 128, 2)
    for y in range(24, 128):
        half = 7 + (y - 24) * 4 // 104
        for x in range(16 - half, 16 + half):
            row = y // 5
            mortar = y % 5 == 4 or (x + 3 * (row % 2)) % 6 == 5
            s.put(0, x, y, (60, 58, 64) if mortar else (96, 94, 102))
    s.rect(0, 6, 20, 26, 24, (50, 48, 56))
    s.rect(0, 9, 8, 23, 20, (40, 40, 48))
    s.rect(0, 11, 9, 21, 19, (120, 112, 90))
    s.rect(0, 8, 4, 24, 8, (50, 48, 56))
    s.rect(0, 13, 0, 19, 4, (50, 48, 56))
    x = 16.0
    for y in range(128):
        x += [1.4, -0.6, 1.1, -1.5, 0.3, -0.9, 1.6, -0.4][(y // 9) % 8] * 0.9
        cx = round(x) - 8
        for dx in (-1, 0, 1):
            s.put(1, cx + dx, y, (255, 255, 255) if dx == 0 else (170, 190, 255, 200))
    s.save(root / "tower/tower.png")
    (root / "tower/tower.sheet.ron").write_text("""Sheet(
    grid: (32, 128),
    unit: 16.0,
    origin: BottomCenter,
    frames: ["tower", "bolt"],
)
""")


# The rain's slants in degrees from straight down, east positive: a streak is drawn turned for each.
SLANTS = {"w10": -10, "w5": -5, "0": 0, "e5": 5, "e10": 10}


def rain(root):
    # Falling streaks, bright and near or faint and far, one pair for each slant: a soft line
    # that thins and fades toward its tail, the end it leaves behind.
    s = Sheet(32, 80, 10)
    for i, degrees in enumerate(SLANTS.values()):
        sin, cos = math.sin(math.radians(degrees)), math.cos(math.radians(degrees))
        for far, (length, half, strength) in enumerate([(70.0, 1.15, 1.0), (44.0, 0.85, 0.55)]):
            for y in range(80):
                for x in range(32):
                    # `along` runs down the fall from the streak's middle; `off` is across it.
                    dx, dy = x - 15.5, y - 39.5
                    along, off = dx * sin + dy * cos, dx * cos - dy * sin
                    t = along / length + 0.5
                    if 0.0 < t < 1.0:
                        a = t ** 1.3 * min(1.0, (1.0 - t) * 12.0) * math.exp(-(off / half) ** 2)
                        if a * strength > 0.004:
                            s.put(2 * i + far, x, y, (205, 224, 255, round(255 * a * strength)))
    s.save(root / "rain/rain.png")
    names = ", ".join(f'"near_{n}", "far_{n}"' for n in SLANTS)
    (root / "rain/rain.sheet.ron").write_text(f"""Sheet(
    grid: (32, 80),
    unit: 64.0,
    kind: Smooth,
    origin: Center,
    frames: [{names}],
)
""")


def main(root):
    root = Path(root)
    street(root)
    lamp(root)
    glow(root)
    halo(root)
    rain(root)
    figure(root)
    tower(root)


if __name__ == "__main__":
    main(sys.argv[1])
