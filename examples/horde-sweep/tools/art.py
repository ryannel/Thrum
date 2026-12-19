"""Draw the sweep kit game's sheets: original, simple pixel art. Usage: python3 art.py ASSETS_DIR"""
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
            self.px[y * self.w + cell * self.cw + x] = c

def blob(s, cell, body, dark, light, eyes):
    cx, cy = 7.5, 8.5
    for y in range(16):
        for x in range(16):
            dx, dy = (x - cx) / 6.2, (y - cy) / 5.6
            d = dx * dx + dy * dy
            if d <= 1.0:
                c = body
                if d > 0.72:
                    c = dark
                elif dy < -0.35 and dx < 0.2:
                    c = light
                s.put(cell, x, y, c + (255,))
    for x in (4, 5, 10, 11):  # feet
        s.put(cell, x, 14, dark + (255,))
    for ex in eyes:
        s.put(cell, ex, 7, (250, 250, 240, 255)); s.put(cell, ex + 1, 7, (250, 250, 240, 255))
        s.put(cell, ex, 8, (250, 250, 240, 255)); s.put(cell, ex + 1, 8, (20, 10, 20, 255))

def main(root):
    root = Path(root)
    crowd = Sheet(16, 16, 4)
    blob(crowd, 0, (96, 150, 64), (38, 62, 30), (150, 196, 98), (4, 9))
    blob(crowd, 1, (124, 74, 156), (52, 28, 70), (176, 128, 204), (6,))
    for y in range(16):  # mote: a soft warm spark
        for x in range(16):
            d = math.hypot(x - 7.5, y - 7.5)
            if d < 1.2: crowd.put(2, x, y, (255, 250, 220, 255))
            elif d < 2.3: crowd.put(2, x, y, (255, 214, 120, 230))
            elif d < 3.4: crowd.put(2, x, y, (255, 170, 70, 110))
    for y in range(3, 13):  # mark: a gold arrow pointing down at the figure
        half = (12 - y) * 0.6 if y >= 7 else 2.0
        for x in range(16):
            dx = abs(x - 7.5)
            if dx <= half + 1.0:
                inner = dx <= half and 4 <= y <= 11
                crowd.put(3, x, y, (255, 214, 64, 255) if inner else (70, 40, 10, 255))
    png(root / "crowd/crowd.png", crowd.w, crowd.h, crowd.px)
    (root / "crowd/crowd.sheet.ron").write_text(
        'Sheet(\n    grid: (16, 16),\n    unit: 16.0,\n    origin: Center,\n'
        '    frames: ["shambler", "lurker", "mote", "mark"],\n)\n')

    hero = Sheet(16, 24, 1)
    def r(x0, y0, x1, y1, c):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                hero.put(0, x, y, c + (255,))
    outline = (24, 20, 36)
    r(4, 1, 11, 8, outline); r(5, 2, 10, 7, (176, 184, 196)); r(6, 5, 9, 7, (240, 200, 160))
    r(6, 5, 6, 5, outline); r(9, 5, 9, 5, outline); r(5, 2, 10, 3, (210, 216, 226))
    r(3, 9, 12, 17, outline); r(4, 10, 11, 16, (56, 104, 200)); r(4, 10, 11, 11, (92, 140, 232))
    r(4, 15, 11, 15, (140, 96, 40)); r(1, 10, 3, 15, outline); r(12, 10, 14, 15, outline)
    r(2, 11, 2, 14, (240, 200, 160)); r(13, 11, 13, 14, (240, 200, 160))
    r(4, 18, 6, 23, outline); r(9, 18, 11, 23, outline); r(5, 18, 5, 21, (70, 60, 90)); r(10, 18, 10, 21, (70, 60, 90))
    r(4, 22, 7, 23, (90, 56, 30)); r(8, 22, 11, 23, (90, 56, 30))
    png(root / "hero/hero.png", hero.w, hero.h, hero.px)
    (root / "hero/hero.sheet.ron").write_text(
        'Sheet(\n    grid: (16, 24),\n    unit: 16.0,\n    origin: BottomCenter,\n    frames: ["stand"],\n)\n')

    ground = Sheet(32, 32, 1)
    for y in range(32):
        for x in range(32):
            d = math.hypot((x - 15.5) / 14.0, (y - 15.5) / 7.5)
            if 0.86 <= d <= 1.0:
                ground.put(0, x, y, (130, 236, 255, 230))
            elif d < 0.86:
                ground.put(0, x, y, (90, 200, 255, 46))
    png(root / "ground/ground.png", ground.w, ground.h, ground.px)
    (root / "ground/ground.sheet.ron").write_text(
        'Sheet(\n    grid: (32, 32),\n    unit: 16.0,\n    origin: Center,\n    frames: ["ring"],\n)\n')

    sweep = Sheet(80, 80, 1)
    for y in range(80):
        for x in range(80):
            dx, dy = x + 0.5 - 40, 40 - (y + 0.5)
            rr = math.hypot(dx, dy)
            a = math.degrees(math.atan2(dy, dx))
            if 14 <= rr <= 38 and abs(a) <= 80:
                t = (rr - 14) / 24  # 0 inner, 1 outer
                ends = min(1.0, (80 - abs(a)) / 22)
                edge = min(1.0, (38 - rr) / 2.0 + 0.35)
                alpha = (0.18 + 0.82 * t ** 1.6) * ends * edge
                c = (int(150 + 105 * t), int(210 + 45 * t), 255)
                if alpha > 0.03:
                    sweep.put(0, x, y, c + (int(round(255 * min(alpha, 1.0))),))
    png(root / "sweep/sweep.png", sweep.w, sweep.h, sweep.px)
    (root / "sweep/sweep.sheet.ron").write_text(
        'Sheet(\n    grid: (80, 80),\n    unit: 16.0,\n    origin: Center,\n    frames: ["arc"],\n)\n')

main(sys.argv[1])
