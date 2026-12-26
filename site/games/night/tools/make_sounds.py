"""Makes every sound of The Long Corridor from arithmetic. Run: python3 tools/make_sounds.py"""
import math, os, random, struct, wave

RATE = 24000
OUT = os.path.join(os.path.dirname(__file__), "..", "assets")
rnd = random.Random(13)
TAU = math.tau


def blank(sec):
    return [0.0] * int(sec * RATE)


def noise(n):
    return [rnd.uniform(-1, 1) for _ in range(n)]


def low(x, hz):
    a = 1 - math.exp(-TAU * hz / RATE)
    y, out = 0.0, []
    for v in x:
        y += a * (v - y)
        out.append(y)
    return out


def high(x, hz):
    return [v - l for v, l in zip(x, low(x, hz))]


def reson(x, hz, q):
    """A two-pole resonator, level near one at its centre."""
    r = math.exp(-math.pi * hz / q / RATE)
    a1, a2, g = 2 * r * math.cos(TAU * hz / RATE), -r * r, (1 - r) * 2
    y1 = y2 = 0.0
    out = []
    for v in x:
        y = g * v + a1 * y1 + a2 * y2
        y2, y1 = y1, y
        out.append(y)
    return out


def add(into, x, at=0.0, gain=1.0):
    s = int(at * RATE)
    for i, v in enumerate(x):
        if s + i >= len(into):
            break
        into[s + i] += v * gain
    return into


def wrap(into, x, at=0.0, gain=1.0):
    s, n = int(at * RATE), len(into)
    for i, v in enumerate(x):
        into[(s + i) % n] += v * gain
    return into


def thump(hz, sec, drop=0.5):
    ph, out = 0.0, []
    for i in range(int(sec * RATE)):
        t = i / RATE
        ph += TAU * hz * (1 - drop * min(1, t / sec)) / RATE
        out.append(math.sin(ph) * math.exp(-5 * t / sec) * min(1, t * 400))
    return out


def hit(sec, hz_low, hz_high, decay):
    x = high(low(noise(int(sec * RATE)), hz_high), hz_low)
    return [v * math.exp(-i / RATE * decay) for i, v in enumerate(x)]


def bell(partials, sec, decay):
    out = blank(sec)
    for hz, g in partials:
        p = rnd.uniform(0, TAU)
        d = decay * (0.7 + hz / 6000)
        for i in range(len(out)):
            t = i / RATE
            out[i] += g * math.sin(TAU * hz * t + p) * math.exp(-t * d)
    return out


def creak(sec, start, end, gain=1.0):
    """Stick and slip: a train of clicks whose rate wanders, through a wooden body."""
    n = int(sec * RATE)
    x, ph, wob = [0.0] * n, 0.0, 0.0
    for i in range(n):
        t = i / n
        wob += rnd.uniform(-1, 1) * 0.02 - wob * 0.002
        ph += (start + (end - start) * t) * (1 + 0.5 * wob + 0.25 * math.sin(t * 23)) / RATE
        if ph >= 1:
            ph -= 1
            x[i] = rnd.uniform(0.6, 1)
    body = blank(sec)
    for hz, q, g in ((410, 14, 9), (780, 18, 9), (1330, 20, 7), (2240, 16, 4)):
        add(body, reson(x, hz, q), 0, g)
    return [v * gain * math.sin(math.pi * (i / n) ** 0.7) ** 0.6 for i, v in enumerate(body)]


def save(name, x, peak=0.8, fade=True):
    m = max(abs(v) for v in x) or 1
    n = len(x)
    path = os.path.join(OUT, name + ".wav")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    data = []
    for i, v in enumerate(x):
        e = min(1, (n - i) / (0.01 * RATE)) if fade else 1
        data.append(int(max(-1, min(1, v / m * peak * e)) * 32767))
    with wave.open(path, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(struct.pack("<%dh" % n, *data))
    print(f"{name:24} {n / RATE:5.2f} s")


# --- steps -----------------------------------------------------------------
for i in range(4):
    x = blank(0.22)
    add(x, thump(88 + 9 * i, 0.13), 0, 0.7)
    add(x, hit(0.05, 500, 2600, 70), 0.0, 0.6)
    add(x, hit(0.05, 700, 3200, 80), 0.05 + 0.01 * i, 0.3)
    save(f"sounds/step_{i + 1}", x, 0.6)
for i in range(3):
    x = blank(0.85)
    add(x, thump(52 + 4 * i, 0.4), 0, 1.0)
    add(x, hit(0.1, 80, 900, 30), 0, 0.8)
    add(x, creak(0.4, 30 + 8 * i, 18), 0.1, 0.25)
    drag = high(low(noise(int(0.45 * RATE)), 1500), 300)
    drag = [v * math.sin(math.pi * k / len(drag)) ** 2 for k, v in enumerate(drag)]
    add(x, drag, 0.38, 0.35)
    save(f"sounds/heavy_{i + 1}", x, 0.9)

# --- doors, locks, keys ----------------------------------------------------
x = blank(1.1)
add(x, hit(0.04, 900, 5000, 90), 0, 0.7)
add(x, creak(0.95, 24, 62), 0.08, 0.9)
save("sounds/door_open", x, 0.7)
x = blank(0.95)
add(x, creak(0.4, 60, 32), 0, 0.5)
add(x, thump(74, 0.3), 0.42, 1.0)
add(x, hit(0.12, 120, 1800, 35), 0.42, 0.9)
add(x, hit(0.04, 1500, 6000, 90), 0.5, 0.5)
save("sounds/door_close", x, 0.8)
x = blank(0.6)
for t in (0, 0.09, 0.15, 0.3, 0.37):
    add(x, hit(0.06, 500, 4000, 60), t, 0.8)
    add(x, thump(140, 0.08), t, 0.5)
save("sounds/rattle", x, 0.7)
x = blank(1.0)
add(x, thump(58, 0.6), 0, 1.4)
add(x, hit(0.25, 60, 1500, 16), 0, 1.0)
add(x, hit(0.12, 500, 3500, 40), 0.06, 0.4)
save("sounds/pound", x, 0.95)
x = blank(1.3)
for k, t in enumerate((0, 0.07, 0.13, 0.24, 0.31)):
    f = 2100 * (1 + 0.13 * ((k * 7) % 5))
    add(x, bell([(f, 1), (f * 1.51, 0.6), (f * 2.37, 0.4), (f * 3.1, 0.2)], 0.9, 7), t, 0.8 - 0.1 * k)
save("sounds/key", x, 0.6)
x = blank(0.9)
for t, g in ((0, 0.5), (0.16, 0.7), (0.42, 1.2)):
    add(x, hit(0.06, 700, 5200, 60), t, g)
    add(x, thump(120, 0.15), t, g)
    add(x, bell([(900, 1), (1430, 0.5)], 0.3, 18), t, 0.25 * g)
save("sounds/unlock", x, 0.8)
x = blank(0.16)
add(x, hit(0.03, 1200, 7000, 120), 0, 1)
add(x, bell([(1900, 1), (3100, 0.6)], 0.14, 40), 0.03, 0.5)
save("sounds/shutter", x, 0.5)

# --- the thing -------------------------------------------------------------
def voice(sec, f0, f1, rough, formants):
    n, ph, src = int(sec * RATE), 0.0, []
    j = 0.0
    for i in range(n):
        t = i / n
        j += rnd.uniform(-1, 1) * 0.08 - j * 0.02
        ph += (f0 + (f1 - f0) * math.sin(math.pi * min(1, t * 1.2) / 2)) * (1 + rough * j) / RATE
        saw = 2 * (ph % 1) - 1
        src.append(saw * 0.7 + rnd.uniform(-1, 1) * 0.5)
    out = blank(sec)
    for hz, q, g in formants:
        add(out, reson(src, hz, q), 0, g)
    return out

x = blank(1.9)
a = voice(1.8, 170, 620, 0.35, ((700, 5, 3), (1350, 7, 3), (2700, 8, 2.4), (3600, 9, 1.5)))
b = voice(1.8, 240, 410, 0.5, ((520, 5, 3), (1900, 6, 2.5)))
for i in range(len(a)):
    t = i / RATE
    e = min(1, t * 14) * math.exp(-max(0, t - 0.6) * 2.6)
    x[i] = math.tanh((a[i] + 0.8 * b[i]) * 1.6) * e
save("sounds/shriek", x, 0.9)
x = blank(1.6)
a = voice(1.5, 70, 46, 0.4, ((180, 4, 3), (420, 5, 3), (900, 6, 1.5)))
for i in range(len(a)):
    t = i / RATE
    x[i] = math.tanh(a[i] * 1.5) * min(1, t * 6) * math.exp(-max(0, t - 0.5) * 3) * (0.7 + 0.3 * math.sin(t * 90))
save("sounds/growl", x, 0.7)
x = blank(1.8)
add(x, thump(48, 1.2), 0, 1.6)
add(x, hit(0.5, 40, 2500, 9), 0, 1.2)
add(x, [math.tanh(v) for v in voice(1.4, 300, 90, 0.6, ((600, 4, 3), (1500, 5, 3), (3000, 6, 2)))], 0.03, 0.7)
x = [v * math.exp(-max(0, i / RATE - 0.4) * 3) for i, v in enumerate(x)]
save("sounds/caught", x, 0.95)
n = int(4.0 * RATE)                       # breath, a loop: in and out twice
src, x = noise(n), blank(4.0)
air = [p * 0.6 + q for p, q in zip(reson(src, 520, 2), reson(src, 1500, 3))]
rattle = reson([1.0 if rnd.random() < 0.004 else 0.0 for _ in range(n)], 210, 6)
for i in range(n):
    t = i / RATE
    e = max(0, math.sin(TAU * t / 2)) ** 1.5 + 0.55 * max(0, -math.sin(TAU * t / 2)) ** 2
    x[i] = air[i] * e + rattle[i] * 9 * max(0, -math.sin(TAU * t / 2))
save("sounds/breath", x, 0.6, fade=False)

# --- the house -------------------------------------------------------------
x = blank(2.0)
for t, f in ((0.0, 1500), (1.0, 1150)):
    add(x, hit(0.02, 1500, 7000, 160), t, 0.7)
    add(x, bell([(f, 1), (f * 1.9, 0.5), (330, 0.7)], 0.25, 28), t, 0.6)
save("sounds/clock", x, 0.5, fade=False)
BOX = [(0, 76), (1, 71), (2, 74), (3, 72), (5, 71), (6, 67), (8, 76), (9, 71), (10, 74), (11, 79), (13, 78), (14, 71),
       (16, 72), (17, 67), (18, 71), (19, 69), (21, 67), (22, 64), (24, 66), (25, 69), (26, 72), (28, 71), (30, 64)]
x = blank(16.0)
for beat, key in BOX:
    f = 440 * 2 ** ((key - 69 + 12) / 12) * (1 + rnd.uniform(-0.004, 0.004))
    t = beat * 0.5 + rnd.uniform(0, 0.03) + 0.02 * max(0, beat - 24)
    wrap(x, bell([(f, 1), (f * 3.01, 0.22), (f * 5.4, 0.1)], 2.2, 2.6), t, 0.6)
save("sounds/music_box", x, 0.45, fade=False)

# --- music: three layers that play in step, 16 s ----------------------------
L = 16.0
def loop_pad(freqs, gain=1.0, slow=1):
    """Whole numbers of turns in the loop, so it has no seam."""
    n, out = int(L * RATE), blank(L)
    for f, g in freqs:
        turns = round(f * L)
        p, m = rnd.uniform(0, TAU), rnd.randint(1, 3) * slow
        for i in range(n):
            u = i / n
            out[i] += g * gain * math.sin(TAU * turns * u + p) * (0.6 + 0.4 * math.sin(TAU * m * u + p))
    return out

calm = loop_pad([(41.2, 1), (41.6, 0.7), (61.7, 0.4), (82.6, 0.25), (123.8, 0.10), (185, 0.05), (196.4, 0.04)])
w = low(noise(int(L * RATE)), 500)
w = [a - b for a, b in zip(w, low(w, 120))]
n = len(w)
for i in range(n):
    u = i / n
    calm[i] += w[i] * 1.6 * (0.35 + 0.3 * math.sin(TAU * u) + 0.25 * math.sin(TAU * 3 * u + 1)) * min(1, i / 4000, (n - i) / 4000)
save("music/calm", calm, 0.42, fade=False)
near = blank(L)
for b in range(16):
    wrap(near, thump(56, 0.24), b, 1.0)
    wrap(near, thump(50, 0.28), b + 0.27, 0.7)
save("music/near", near, 0.75, fade=False)
hunt = loop_pad([(82.4, 0.3), (87.3, 0.3), (164.8, 0.14), (174.6, 0.14), (185.0, 0.12), (349, 0.05), (370, 0.05)], 1, 4)
for b in range(64):
    f = (55, 55, 58.3, 55)[b // 4 % 4]
    s = [math.tanh(3 * math.sin(TAU * f * i / RATE)) * math.exp(-i / RATE * 14) for i in range(int(0.24 * RATE))]
    wrap(hunt, s, b * 0.25, 0.55 if b % 2 else 0.9)
    if b % 2 == 0:
        wrap(hunt, hit(0.08, 2500, 9000, 60), b * 0.25, 0.25)
save("music/hunt", hunt, 0.6, fade=False)
dawn = blank(L)
for t, chord in ((0, (52, 59, 64, 68)), (4, (57, 61, 64, 69)), (8, (52, 56, 64, 71)), (12, (54, 59, 63, 66))):
    for k in chord:
        f = 440 * 2 ** ((k - 69) / 12)
        s = [math.sin(TAU * f * i / RATE) * math.sin(math.pi * i / (5 * RATE)) ** 1.3 + 0.3 * math.sin(TAU * 2 * f * i / RATE + 1) * math.sin(math.pi * i / (5 * RATE)) ** 3
             for i in range(5 * RATE)]
        wrap(dawn, s, t, 0.25)
for _ in range(16):                       # birds
    t, f = rnd.uniform(0, L), rnd.uniform(2600, 4200)
    for k in range(rnd.randint(2, 6)):
        ph, s = 0.0, []
        for i in range(int(0.07 * RATE)):
            u = i / (0.07 * RATE)
            ph += TAU * f * (1 + 0.18 * math.sin(math.pi * u)) / RATE
            s.append(math.sin(ph) * math.sin(math.pi * u))
        wrap(dawn, s, t + k * 0.12, 0.07)
save("music/dawn", dawn, 0.45, fade=False)
for name, text in (("night", 'Music(loop_from: 0.0, layers: ["calm.wav", "near.wav", "hunt.wav"])\n'), ("dawn", "Music(loop_from: 0.0)\n")):
    with open(os.path.join(OUT, "music", name + ".music.ron"), "w") as f:
        f.write(text)
