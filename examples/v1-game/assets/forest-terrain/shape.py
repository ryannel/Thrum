"""The authored bare valley in world metres. -Z is toward the head of the valley."""

from array import array
from math import exp, floor, sin
from pathlib import Path
import sys
import zlib

STEP = 2
TILE = 64
COLS, ROWS = 8, 12
X0, Z0 = -512, -1408
NX, NZ = COLS * TILE + 1, ROWS * TILE + 1

# Yosemite 3DEP elevations in sixteenths of an authored metre, after the
# survey is cropped and remapped into the bounded valley. See provenance.
SURVEY_PATH = Path(__file__).with_name("survey-relief.u16.zlib")
SURVEY = array("H", zlib.decompress(SURVEY_PATH.read_bytes()))
if sys.byteorder != "little":
    SURVEY.byteswap()
if len(SURVEY) != NX * NZ:
    raise ValueError("Survey relief disagrees with the authored grid")


def elevation_from_survey(x, z):
    i = max(0, min(NX - 1, int((x-X0) / STEP)))
    j = max(0, min(NZ - 1, int((z-Z0) / STEP)))
    return SURVEY[i + NX*j] / 16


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
    spur = 18 * exp(-((x - 154) / 67) ** 2 - ((z + 48) / 71) ** 2)
    talus = smooth(8, 19, banks + walls + shoulder)
    detail = talus * (
        2.3 * noise(x + 0.7 * z, z * 0.29, 24)
        + 1.65 * noise(x, z, 13)
        + 0.94 * noise(x, z, 7)
        + 0.47 * noise(x + 0.2 * z, z, 4.1)
    )
    gravel = 0.19 * noise(x, z, 8) * (1 - smooth(6, 9, d))
    local = bed + banks + walls + shoulder + spur + detail + gravel
    survey = 7 + elevation_from_survey(x, z)
    # Carry another piece of surveyed relief across the head of the valley.
    # Its diagonal flank emerges between the existing walls instead of
    # raising the whole horizon. Fade its foot into the real survey.
    rear_z = z + 1268 + 0.19 * (x + 174)
    rear_x = x + 172 + 0.22 * rear_z
    west = exp(-((rear_x + 77) / 58) ** 2 - ((rear_z - 12) / 80) ** 2)
    crest = exp(-(rear_x / 61) ** 2 - (rear_z / 73) ** 2)
    spur = exp(-((rear_x - 75) / 64) ** 2 - ((rear_z + 12) / 101) ** 2)
    talus = smooth(1080, 1180, -z) * (1 - smooth(1350, 1408, -z))
    if talus > 0:
        # The envelope places the skyline; shifted survey samples give its
        # flank connected ravines and irregular ledges at the same scale.
        relief = elevation_from_survey(x - 184, z + 88) - 100
        survey += talus * (190 * west + 246 * crest + 126 * spur
                           + 0.74 * max(west, crest, spur) * relief)
    # A lower ridge on the opposite wall crosses under the far crest, leaving
    # a visible gap in height and distance between those two silhouettes.
    flank = smooth(-362, -244, x) * (1 - smooth(-176, -82, x))
    middle_z = -z - 869 - 0.37 * (x + 185)
    slope = smooth(-170, -4, middle_z) * (1 - smooth(2, 133, middle_z))
    if flank > 0 and slope > 0:
        ledges = elevation_from_survey(x - 228, z - 220)
        survey += flank * slope * max(0, 1.10 * ledges - 12)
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
        (77, 20, -114, -640, 92),
        (83, 9, -126, -640, 96),
        (85, 0, -117, -640, 96),
        (86, -11, -83, -640, 96),
        (77, -27, -16, -640, 96),
    ],
}
