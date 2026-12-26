"""Makes every model, picture and sound of Rollaway from nothing. Run: python3 tools/make_assets.py"""
import json, math, random, struct, wave, zlib
from array import array
from pathlib import Path

A = Path(__file__).resolve().parent.parent / "assets"
RATE = 44100
random.seed(7)

# ---------------------------------------------------------------- pictures
def png(w, h, pixel):
    rows = bytearray()
    for y in range(h):
        rows.append(0)
        for x in range(w):
            for c in pixel(x, y):
                rows.append(max(0, min(255, int(c))))
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b""))

def mix(a, b, t):
    t = max(0.0, min(1.0, t))
    return tuple(x + (y - x) * t for x, y in zip(a, b))

def smooth(a, b, x):
    t = max(0.0, min(1.0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)

def marble(w, h):
    navy, cream, coral = (22, 58, 120), (250, 240, 222), (240, 92, 66)
    def pixel(x, y):
        lon, lat = (x + .5) / w * 2 * math.pi, (y + .5) / h * math.pi
        px, py, pz = math.sin(lat) * math.cos(lon), math.cos(lat), math.sin(lat) * math.sin(lon)
        warp = 0.35 * math.sin(3.1 * px + 1.3) + 0.3 * math.sin(4.3 * pz + 2 * py) + 0.12 * math.sin(9 * px + 7 * py)
        band = py * 1.1 + warp
        c = mix(navy, cream, smooth(.05, .09, band) * (1 - smooth(.34, .38, band)))
        c = mix(c, coral, smooth(-.42, -.38, band) * (1 - smooth(-.26, -.22, band)))
        c = mix(c, coral, smooth(.62, .66, band))
        return mix(c, (12, 30, 70), 0.10 * (1 + math.sin(17 * band + 6 * px)))
    return png(w, h, pixel)

def wood(n):
    grain = [random.random() for _ in range(n)]
    def pixel(x, y):
        u, v = x / n, y / n
        frame = min(u, v, 1 - u, 1 - v)
        plank = int(v * 5)
        across = v if frame >= .13 else (u if min(u, 1 - u) < min(v, 1 - v) else v)
        g = grain[int(across * n) % n]
        c = mix((214, 160, 96), (190, 132, 74), g)
        c = mix(c, (232, 182, 118), .5 * (plank % 2))
        if frame < .13:
            c = mix((176, 112, 58), (160, 98, 48), g)
        edge = abs(frame - .13)
        if edge < .012 or frame < .012:
            c = mix(c, (92, 54, 26), .75)
        if frame > .14 and (v * 5) % 1 < .06:
            c = mix(c, (92, 54, 26), .7)
        for a, b in ((.065, .065), (.935, .065), (.065, .935), (.935, .935)):
            if math.hypot(u - a, v - b) < .02:
                c = (70, 60, 58)
        return c
    return png(n, n, pixel)

def weight(n, ground, ink, border, wide=1.0):
    """A kettle weight: the mark that says 'something heavy' on the block and on the plate."""
    def pixel(x, y):
        u, v = (x + .5) / n - .5, (y + .5) / n - .5
        if max(abs(u), abs(v)) > .44 if wide == 1 else abs(v) > .42 or abs(u) > .5 - .08 / wide:
            return border
        u, v = u * wide * .8 if wide != 1 else u, v / (1 if wide == 1 else .8)
        inside = False
        if -.08 < v < .28 and abs(u) < .16 + (v + .08) * .30:
            inside = True
        r = math.hypot(u, v + .16)
        if .055 < r < .115:
            inside = True
        return ink if inside else ground
    return png(n, n, pixel)

def checks(w, h, n):
    return png(w, h, lambda x, y: (245, 243, 238) if (x // n + y // n) % 2 else (34, 36, 48))

# ---------------------------------------------------------------- models
def glb(path, positions, normals, uvs, indices, image, metallic, roughness):
    blob = bytearray(); views = []
    def view(data, target=None):
        while len(blob) % 4: blob.append(0)
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data), **({"target": target} if target else {})})
        blob.extend(data)
        return len(views) - 1
    f = lambda rows: struct.pack(f"<{sum(map(len, rows))}f", *[c for r in rows for c in r])
    low = [min(p[i] for p in positions) for i in range(3)]
    high = [max(p[i] for p in positions) for i in range(3)]
    p, n, t = view(f(positions), 34962), view(f(normals), 34962), view(f(uvs), 34962)
    i = view(struct.pack(f"<{len(indices)}H", *indices), 34963)
    im = view(image)
    doc = {
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}, "indices": 3, "material": 0}]}],
        "accessors": [
            {"bufferView": p, "componentType": 5126, "count": len(positions), "type": "VEC3", "min": low, "max": high},
            {"bufferView": n, "componentType": 5126, "count": len(normals), "type": "VEC3"},
            {"bufferView": t, "componentType": 5126, "count": len(uvs), "type": "VEC2"},
            {"bufferView": i, "componentType": 5123, "count": len(indices), "type": "SCALAR"}],
        "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": metallic, "roughnessFactor": roughness}}],
        "textures": [{"source": 0, "sampler": 0}], "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 33071}],
        "images": [{"bufferView": im, "mimeType": "image/png"}], "bufferViews": views, "buffers": [{"byteLength": 0}]}
    while len(blob) % 4: blob.append(0)
    doc["buffers"][0]["byteLength"] = len(blob)
    text = json.dumps(doc).encode(); text += b" " * (-len(text) % 4)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(struct.pack("<4sII", b"glTF", 2, 12 + 8 + len(text) + 8 + len(blob))
                     + struct.pack("<I4s", len(text), b"JSON") + text + struct.pack("<I4s", len(blob), b"BIN\0") + blob)

def sphere(radius, across, down):
    ps, ns, ts, ix = [], [], [], []
    for j in range(down + 1):
        for i in range(across + 1):
            lon, lat = i / across * 2 * math.pi, j / down * math.pi
            n = (math.sin(lat) * math.cos(lon), math.cos(lat), math.sin(lat) * math.sin(lon))
            ns.append(n); ps.append(tuple(radius * c for c in n)); ts.append((i / across, j / down))
    w = across + 1
    for j in range(down):
        for i in range(across):
            a, b, c, d = j * w + i, j * w + i + 1, (j + 1) * w + i, (j + 1) * w + i + 1
            ix += [a, b, c, b, d, c]
    return ps, ns, ts, ix

def box(w, h, d, bevel=.05):
    """A box with chamfered edges, so that its rims catch the light."""
    ps, ns, ts, ix = [], [], [], []
    half = (w / 2, h / 2, d / 2)
    def quad(points, normal, uv):
        k = len(ps)
        e1 = [points[1][i] - points[0][i] for i in range(3)]; e2 = [points[2][i] - points[0][i] for i in range(3)]
        cr = (e1[1]*e2[2]-e1[2]*e2[1], e1[2]*e2[0]-e1[0]*e2[2], e1[0]*e2[1]-e1[1]*e2[0])
        if sum(a * b for a, b in zip(cr, normal)) < 0:
            points, uv = points[::-1], uv[::-1]
        ps.extend(points); ns.extend([normal] * len(points)); ts.extend(uv)
        for q in range(1, len(points) - 1): ix.extend([k, k + q, k + q + 1])
    def corner(axis, s, u, su, v, sv):
        p = [0, 0, 0]; p[axis] = s * half[axis]; p[u] = su * (half[u] - bevel); p[v] = sv * (half[v] - bevel)
        return tuple(p)
    e = bevel / w
    for axis, u, v in ((0, 2, 1), (1, 0, 2), (2, 0, 1)):
        for s in (-1, 1):
            n = [0, 0, 0]; n[axis] = s
            pts = [corner(axis, s, u, a, v, b) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            flip = -1 if v == 1 else 1
            quad(pts, tuple(n), [(.5 + a * (.5 - e), .5 + flip * b * (.5 - e)) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))])
    r = math.sqrt(.5)
    for a, b, c in ((0, 1, 2), (1, 2, 0), (0, 2, 1)):
        for sa in (-1, 1):
            for sb in (-1, 1):
                n = [0, 0, 0]; n[a] = sa * r; n[b] = sb * r
                quad([corner(a, sa, b, sb, c, -1), corner(a, sa, b, sb, c, 1), corner(b, sb, a, sa, c, 1), corner(b, sb, a, sa, c, -1)],
                     tuple(n), [(e / 2, .1), (e / 2, .9), (e, .9), (e, .1)])
    t = math.sqrt(1 / 3)
    for sx in (-1, 1):
        for sy in (-1, 1):
            for sz in (-1, 1):
                quad([corner(0, sx, 1, sy, 2, sz), corner(1, sy, 0, sx, 2, sz), corner(2, sz, 0, sx, 1, sy)],
                     (sx * t, sy * t, sz * t), [(e / 2, e / 2)] * 3)
    return ps, ns, ts, ix

FONT = {"R": "11110 10001 10001 11110 10100 10010 10001", "O": "01110 10001 10001 10001 10001 10001 01110",
        "L": "10000 10000 10000 10000 10000 10000 11111", "A": "01110 10001 10001 11111 10001 10001 10001",
        "W": "10001 10001 10001 10101 10101 11011 10001", "Y": "10001 10001 01010 00100 00100 00100 00100"}

def lettering(word, cell, depth):
    """A word of blocks. The fronts take the left half of the picture, the sides the right."""
    ps, ns, ts, ix = [], [], [], []
    left = -(len(word) * 6 - 1) * cell / 2
    for k, letter in enumerate(word):
        for r, row in enumerate(FONT[letter].split()):
            for c, on in enumerate(row):
                if on == "0": continue
                x, y = left + (k * 6 + c + .5) * cell, (3 - r) * cell
                bp, bn, bt, bi = box(cell, cell, depth, .001)
                base = len(ps)
                ps += [(a + x, b + y, d) for a, b, d in bp]; ns += bn; ix += [base + i for i in bi]
                ts += [(.25 if abs(n[2]) > .9 else .75, .5) for n in bn]
    return ps, ns, ts, ix

# ---------------------------------------------------------------- sounds
def save(name, samples, peak=.85):
    top = max(1e-9, max(abs(s) for s in samples))
    data = array("h", (int(32767 * peak * s / top) for s in samples))
    path = A / "sounds" / f"{name}.wav" if "/" not in name else A / f"{name}.wav"
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as f:
        f.setnchannels(1); f.setsampwidth(2); f.setframerate(RATE); f.writeframes(data.tobytes())

def blank(s): return [0.0] * int(s * RATE)

def noise(s, low, high):
    """Noise between two frequencies, by one-pole filters run twice."""
    out, a, b, c, d = [], 0, 0, 0, 0
    kl, kh = 1 - math.exp(-2 * math.pi * high / RATE), 1 - math.exp(-2 * math.pi * low / RATE)
    for _ in range(int(s * RATE)):
        x = random.uniform(-1, 1)
        a += kl * (x - a); b += kl * (a - b); c += kh * (b - c); y = b - c; d += kh * (y - d)
        out.append(y - d)
    return out

def loop(samples, fade=.3):
    """Fold the tail over the head, so that the end runs into the start."""
    k = int(fade * RATE); body = samples[:-k]
    for i in range(k):
        t = i / k
        body[i] = body[i] * math.sqrt(t) + samples[len(body) + i] * math.sqrt(1 - t)
    return body

def tone(out, at, freq, length, gain, partials=((1, 1),), attack=.004, bend=0.0):
    start = int(at * RATE)
    for mult, level, *decay in partials:
        tau = length * (decay[0] if decay else 1); phase = 0
        for i in range(int(tau * 5 * RATE)):
            if start + i >= len(out): break
            t = i / RATE
            phase += 2 * math.pi * freq * mult * (1 + bend * math.exp(-t * 30)) / RATE
            out[start + i] += gain * level * min(1, t / attack) * math.exp(-t / tau) * math.sin(phase)

def struck(freqs, tau, hiss, seconds, bend=0.0):
    out = blank(seconds)
    for k, f in enumerate(freqs): tone(out, 0, f, tau / (1 + .5 * k), 1 / (1 + .7 * k), attack=.0015, bend=bend)
    for i, x in enumerate(noise(.05, 300, 5000)): out[i] += hiss * 6 * x * math.exp(-i / RATE / .009)
    return out

BELL = ((1, 1), (2.0, .45, .7), (3.01, .22, .45), (5.4, .10, .2))
MARIMBA = ((1, 1), (3.93, .22, .25), (9.2, .06, .1))
def hz(note): return 440 * 2 ** ((note - 69) / 12)

def sounds():
    r = noise(3.3, 45, 420); g = noise(3.3, 700, 2400)
    wob = [1 + .35 * math.sin(2 * math.pi * 7 * i / RATE / 1.0) for i in range(len(r))]
    save("roll", loop([a * w * 1.6 + b * .16 * w for a, b, w in zip(r, g, wob)]), .8)
    save("wind", loop(noise(5.3, 160, 900), .5), .5)
    for i, f in enumerate((92, 104, 84)): save(f"bump_{i+1}", struck((f, f * 2.3, f * 4.1), .075, .5, .45, .8))
    for i, f in enumerate((330, 392, 290)): save(f"crate_{i+1}", struck((f, f * 2.72, f * 4.9), .035, .7, .3, .15))
    clank = struck((174, 421, 733, 1190), .16, .8, .9); save("iron", clank)
    s = blank(.6); tone(s, 0, 210, .11, 1, ((1, 1), (2.02, .4, .6), (3.1, .2, .4)), bend=-.45); tone(s, 0, 640, .03, .4); save("rubber", s)
    s = blank(1.6)
    for k, n in enumerate((76, 83, 88)): tone(s, k * .085, hz(n), .28, .7, BELL)
    save("checkpoint", s)
    s = blank(3.6)
    for k, n in enumerate((67, 72, 76, 79, 84)): tone(s, k * .11, hz(n), .32, .6, BELL)
    for n in (60, 67, 76, 84, 91): tone(s, .62, hz(n), .75, .42, BELL)
    save("finish", s)
    s = blank(.9)
    phase = 0
    for i in range(len(s)):
        t = i / RATE; f = 620 * math.exp(-t * 1.9); phase += 2 * math.pi * f / RATE
        s[i] = math.sin(phase + .6 * math.sin(phase * .5)) * min(1, t / .02) * max(0, 1 - t / .9) ** 1.4
    save("fall", s, .5)
    s = noise(1.3, 60, 380); saw = blank(1.3)
    for i in range(len(s)):
        t = i / RATE; env = min(1, t / .06) * min(1, (1.3 - t) / .2)
        s[i] = env * (s[i] * 2.2 + .10 * math.sin(2 * math.pi * 71 * t) * (1 + .6 * math.sin(2 * math.pi * 17 * t)))
    save("gate", s, .75)
    s = blank(.5); tone(s, 0, 523, .05, 1, BELL); tone(s, .09, 784, .09, 1, BELL); save("plate_on", s, .7)
    s = blank(.5); tone(s, 0, 523, .05, 1, BELL); tone(s, .09, 349, .09, 1, BELL); save("plate_off", s, .6)

def music():
    """Eight bars at 96 to the minute, marimba over a soft bass: light enough to hear all day."""
    beat = 60 / 96; bars = 8; length = bars * 4 * beat
    out = blank(length + 2.0)
    chords = [(48, (60, 64, 67, 71)), (45, (60, 64, 67, 69)), (41, (60, 65, 69, 72)), (43, (59, 62, 67, 74)),
              (48, (60, 64, 67, 71)), (52, (59, 64, 67, 71)), (41, (57, 60, 65, 69)), (43, (59, 62, 65, 67))]
    steps = (0, 2, 1, 3, 2, 1, 3, 2)
    for bar, (root, notes) in enumerate(chords):
        at = bar * 4 * beat
        for b in (0, 1.5, 2.5): tone(out, at + b * beat, hz(root), .28, .55 if b == 0 else .3, ((1, 1), (2, .3, .5)), attack=.012)
        for k, s in enumerate(steps):
            if (bar + k) % 7 == 5: continue
            swing = .045 if k % 2 else 0
            tone(out, at + (k * .5 + swing) * beat, hz(notes[s] + (12 if (bar % 2 and k > 4) else 0)), .16, .32 + .1 * (k % 4 == 0), MARIMBA)
        for n in notes[1:3]: tone(out, at, hz(n + 12), 1.0, .05, ((1, 1), (2, .2)), attack=.5)
    n = int(length * RATE)
    for i in range(n, len(out)): out[i - n] += out[i]
    save("music/drift", out[:n], .7)
    (A / "music" / "drift.music.ron").write_text("Music(loop_from: 0.0)\n")

if __name__ == "__main__":
    M = A / "models"
    glb(M / "ball.glb", *sphere(.5, 48, 24), marble(768, 384), 0.0, .16)
    glb(M / "crate.glb", *box(.9, .9, .9, .03), wood(256), 0.0, .75)
    glb(M / "block.glb", *box(1.8, 1.8, 1.8, .08), weight(256, (62, 68, 86), (255, 196, 64), (40, 44, 58)), .55, .42)
    glb(M / "plate.glb", *box(2.2, .16, 2.2, .04), weight(256, (232, 232, 236), (62, 68, 86), (255, 196, 64)), 0.0, .5)
    glb(M / "gate.glb", *box(3.4, 2.0, .4, .05), weight(384, (74, 86, 130), (255, 196, 64), (48, 56, 92), 1.7), .3, .45)
    glb(M / "banner.glb", *box(7.0, 1.0, .12, .01), checks(448, 64, 32), 0.0, .7)
    glb(M / "title.glb", *lettering("ROLLAWAY", .19, .3), png(8, 4, lambda x, y: (26, 52, 104) if x < 4 else (229, 96, 74)), 0.0, .45)
    sounds(); music()
