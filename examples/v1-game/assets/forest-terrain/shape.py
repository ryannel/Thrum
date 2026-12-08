"""The authored bare valley in world metres. -Z is toward the head of the valley."""

from array import array
from math import exp, floor, sin
from pathlib import Path
import sys
import zlib

STEP = 2
TILE = 64
COLS, ROWS = 8, 18
X0, Z0 = -512, -2176
NX, NZ = COLS * TILE + 1, ROWS * TILE + 1

# Yosemite 3DEP elevations in sixteenths of an authored metre, after the
# survey is cropped and remapped into the bounded valley. See provenance.
SURVEY_PATH = Path(__file__).with_name("survey-relief.u16.zlib")
SURVEY_Z0, SURVEY_NZ = -1408, 769
SURVEY = array("H", zlib.decompress(SURVEY_PATH.read_bytes()))
if sys.byteorder != "little":
    SURVEY.byteswap()
if len(SURVEY) != NX * SURVEY_NZ:
    raise ValueError("Survey relief disagrees with the authored grid")


def elevation_from_survey(x, z):
    u = min(NX - 1, max(0, (x - X0) / STEP))
    v = min(SURVEY_NZ - 1, max(0, (z - SURVEY_Z0) / STEP))
    i, j = min(NX - 2, int(u)), min(SURVEY_NZ - 2, int(v))
    a, b = u - i, v - j
    k = i + NX * j
    return ((1 - b) * ((1 - a) * SURVEY[k] + a * SURVEY[k + 1])
            + b * ((1 - a) * SURVEY[k + NX] + a * SURVEY[k + NX + 1])) / 16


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


def ridged(x, z, period):
    """Sharp crests and soft troughs: folded lattice noise, squared."""
    return (1 - abs(noise(x, z, period))) ** 2


def channel(z):
    return -23 + 20 * sin(-z / 77) + 35 * smooth(-25, 490, -z)


def ridge(x, distance, *, centre, depth, width, foot, crown, tilt):
    """A crooked surveyed crest with a long talus apron and a steeper far face."""
    dx = x - centre
    along = abs(dx) / width
    reach = 1 - smooth(0.10, 1, along)
    if reach == 0:
        return 0
    spine = depth + tilt * dx + 36 * noise(x, depth, 112) + 15 * noise(x, depth, 41)
    cross = distance - spine
    section = (smooth(-foot, -30, cross) * (1 - smooth(16, 0.53 * foot, cross)))
    if section == 0:
        return 0
    rock = elevation_from_survey(0.94 * dx - 120, -980 + 1.7 * cross + .21 * dx)
    cuts = 28 * noise(x + 0.42 * cross, 0.20 * cross + depth, 57)
    return reach * section * (crown + 0.68 * (rock - 130) + cuts)


def headwall(x, z, survey):
    """Three real surfaces, offset in plan so the eye can read behind each crest."""
    distance = -z
    # Keep the two surveyed walls, but leave a lower throat down the bend.
    throat = (1 - smooth(48, 366, abs(x - channel(z)))) * smooth(190, 450, distance)
    relief = survey - max(0, survey - 35) * (0.74 * throat)
    local_range = 1 - smooth(1080, 1420, distance)
    floor = 31 + 0.016 * distance + 8 * noise(x, z, 90)
    base = floor + (relief - floor) * local_range
    middle = ridge(x, distance, centre=-196, depth=696, width=262,
                   foot=264, crown=129, tilt=.31)
    back = ridge(x, distance, centre=-290, depth=1192, width=300,
                 foot=304, crown=198, tilt=-.28)
    skyline = ridge(x, distance, centre=-102, depth=1780, width=504,
                    foot=410, crown=505, tilt=.32)
    east_peak = ridge(x, distance, centre=240, depth=1930, width=282,
                      foot=390, crown=500, tilt=-.35)
    head = ridge(x, distance, centre=-13, depth=1810, width=152,
                 foot=233, crown=208, tilt=.59)
    return base + middle + back + max(skyline, east_peak) + .27 * min(skyline, east_peak) + head


def elevation(x, z):
    d = abs(x - channel(z))
    axial = smooth(12, 340, d)
    bed = 7 + 0.022 * (-z) + 0.5 * sin(z / 37)
    banks = 3.1 * smooth(5, 15, d) + 12 * smooth(18, 83, d)
    walls = axial * (32 + 22 * noise(x + 24, z, 133) + 10 * noise(x, z, 48))
    shoulder_x = 68 + 0.10 * (z + 32)
    shoulder = 21 * exp(-((x - shoulder_x) / 14) ** 2 - ((z + 20) / 22) ** 2)
    shoulder += 5.3 * exp(-((x - shoulder_x + 9) / 7) ** 2 - ((z + 11) / 13) ** 2)
    shoulder += 3.8 * exp(-((x - shoulder_x + 3) / 11) ** 2 - ((z + 29) / 8) ** 2)
    crease = z + 15 - (x - shoulder_x) * .54
    shoulder -= 3.4 * exp(-(crease / 3.8) ** 2 - ((x - shoulder_x) / 15) ** 2)
    # Exposed ribs interrupt the long, convex shoulder face. Toward the
    # bank the ribs taper into the talus instead of turning into stripes.
    shoulder_spread = exp(-((x - shoulder_x + 4) / 16) ** 2 - ((z + 21) / 23) ** 2)
    bedding = z + .68 * (x - shoulder_x) + 2.2 * noise(x, z, 17)
    shoulder += shoulder_spread * (
        3.9 * exp(-((bedding + 12) / 3.3) ** 2)
        - 2.5 * exp(-((bedding + 4) / 2.8) ** 2)
        + 2.1 * exp(-((bedding - 1) / 5.2) ** 2)
    )
    spur = 18 * exp(-((x - 154) / 67) ** 2 - ((z + 48) / 71) ** 2)
    talus = smooth(8, 19, banks + walls + shoulder)
    # Crags break the raised ground into crests and gullies at two scales, so
    # slopes and the shoulder silhouette are no longer smooth rounded forms.
    detail = talus * (
        2.3 * noise(x + 0.7 * z, z * 0.29, 24)
        + 1.65 * noise(x, z, 13)
        + 0.94 * noise(x, z, 7)
        + 0.47 * noise(x + 0.2 * z, z, 4.1)
        + 5.2 * ridged(x + 0.35 * z, z - 0.2 * x, 21)
        + 2.4 * ridged(x - 0.5 * z, z + 0.3 * x, 8.5)
    )
    gravel = 0.19 * noise(x, z, 8) * (1 - smooth(6, 9, d))
    local = bed + banks + walls + shoulder + spur + detail + gravel
    survey = headwall(x, z, 7 + elevation_from_survey(x, z))
    # Step the west wall down toward the bend. Looking along its rim can
    # then pick out a darker near buttress, the blue middle ridge behind it
    # and the lower survey skyline to the left of the far crest.
    west_wall = 1 - smooth(-206, -101, x)
    forward = smooth(152, 306, -z) * (1 - smooth(390, 623, -z))
    inner = smooth(-490, -388, x)
    survey -= max(0, survey - 22) * 0.53 * west_wall * inner * forward
    blend = max(smooth(98, 335, -z), smooth(115, 295, abs(x)))
    return local + (survey - local) * blend


# Start from the outer bank, then turn uphill through the opening behind the near shoulder.
# Walk coordinates are x,z, look-at x,z and look height above that point.
ROUTES = {
    "open-bank": [
        (-4, 37, -8, -790, 106),
        (-6, 24, -12, -790, 106),
        (-7, 11, -13, -790, 106),
        (-7, -3, -13, -790, 106),
    ],
    "shoulder-opening": [
        (70, 43, -195, -850, 63),
        (77, 39, -190, -850, 63),
        (83, 35, -174, -850, 66),
        (91, 29, -150, -850, 70),
        (104, 33, -110, -850, 78),
    ],
}
