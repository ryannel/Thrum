"""The authored bare valley in world metres. -Z is toward the head of the valley."""

from math import cos, exp, floor, hypot, sin

STEP = 4
TILE = 32
COLS, ROWS = 8, 12
X0, Z0 = -512, -1408
NX, NZ = COLS * TILE + 1, ROWS * TILE + 1


def smooth(a, b, x):
    t = min(1.0, max(0.0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def noise(x, z, period):
    """Continuous signed lattice noise; seeded by integer coordinates."""
    u, v = x / period, z / period
    i, j = floor(u), floor(v)
    u, v = smooth(0, 1, u - i), smooth(0, 1, v - j)

    def lattice(a, b):
        m = ((a * 198491317) ^ (b * 6542989) ^ 0x7FC0A871) & 0xFFFFFFFF
        m = ((m ^ (m >> 16)) * 0x45D9F3B) & 0xFFFFFFFF
        return (m & 65535) / 32767.5 - 1

    return (
        (1 - v) * ((1 - u) * lattice(i, j) + u * lattice(i + 1, j))
        + v * ((1 - u) * lattice(i, j + 1) + u * lattice(i + 1, j + 1))
    )


def channel(z):
    return -23 + 20 * sin(-z / 77) + 35 * smooth(-25, 490, -z)


def ridge(x, z, centre, span, peak, shift, phase):
    """A broken range with staggered saddles and a steeper side facing the valley."""
    # Break the strike into uneven massifs. A broad buttress and a narrow
    # drainage gully should continue down the face, not appear as horizontal rings.
    bend = x + 24 * noise(x, z, 83)
    spine = centre + 0.19 * x + 31 * sin(x / 88 + phase)
    spine += 18 * noise(x, centre, 97) + 8 * noise(x, centre, 36)
    crest = 0.59 + 0.21 * cos((x - shift) / 86) + 0.10 * sin(x / 37 + phase)
    crest += 0.13 * noise(x, centre, 69) + 0.075 * noise(x, centre, 29)
    distance = abs(z - spine) / (span * (1 if z > spine else 1.4))
    front = max(0.0, 1 - distance)
    runnel = smooth(0.00, 0.63, noise(bend + z * 0.28, centre, 28))
    weathering = (0.18 * runnel + 0.08 * noise(bend + z * 0.4, z * 0.22, 38))
    return peak * (crest - weathering * smooth(0.0, 0.34, distance)) * front ** 1.45


def elevation(x, z):
    d = abs(x - channel(z))
    axial = smooth(12, 340, d)
    bed = 7 + 0.022 * (-z) + 0.5 * sin(z / 37)
    banks = 3.1 * smooth(5, 15, d) + 12 * smooth(18, 83, d)
    walls = axial * (32 + 22 * noise(x + 24, z, 133) + 10 * noise(x, z, 48))
    ranges = max(
        ridge(x, z, -345, 203, 121, -265, 2.4) * smooth(30, 230, d),
        ridge(x, z, -620, 213, 203, 200, 1.0) * smooth(8, 175, d),
        ridge(x, z, -862, 224, 301, 55, 4.1),
        ridge(x, z, -1234, 225, 543, -110, 1.65),
    )
    shoulder_x = 68 + 0.10 * (z + 32)
    shoulder = 21 * exp(-((x - shoulder_x) / 14) ** 2 - ((z + 20) / 22) ** 2)
    shoulder += 5.3 * exp(-((x - shoulder_x + 9) / 7) ** 2 - ((z + 11) / 13) ** 2)
    shoulder += 3.8 * exp(-((x - shoulder_x + 3) / 11) ** 2 - ((z + 29) / 8) ** 2)
    crease = z + 15 - (x - shoulder_x) * .54
    shoulder -= 3.4 * exp(-(crease / 3.8) ** 2 - ((x - shoulder_x) / 15) ** 2)
    spur = 18 * exp(-((x - 154) / 67) ** 2 - ((z + 48) / 71) ** 2)
    talus = smooth(8, 19, banks + walls + ranges)
    detail = talus * (
        2.3 * noise(x + 0.7 * z, z * 0.29, 24)
        + 1.65 * noise(x, z, 13)
        + 0.62 * noise(x, z, 7)
    )
    gravel = 0.19 * noise(x, z, 8) * (1 - smooth(6, 9, d))
    return bed + banks + walls + ranges + shoulder + spur + detail + gravel


# Start from the outer bank, then turn uphill through the opening behind the near shoulder.
# Walk coordinates are x,z, look-at x,z and look height above that point.
ROUTES = {
    "open-bank": [
        (-4, 37, -8, -460, 45),
        (-6, 24, -12, -460, 46),
        (-7, 11, -13, -460, 46),
        (-7, -3, -13, -460, 46),
    ],
    "shoulder-opening": [
        (77, 20, -114, -570, 68),
        (83, 9, -126, -570, 70),
        (85, 0, -117, -570, 71),
        (86, -11, -83, -570, 71),
        (77, -27, -16, -570, 72),
    ],
}
