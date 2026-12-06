#!/usr/bin/env python3
"""Bake connected banks in the shared local cloud profile grid."""
from math import cos, floor, sin, sqrt, tau
from random import Random
from pathlib import Path

SIDE = 33

# Each tuple is a centre and three radii in the local frame (x, height, z).
# A shallow lower body ties crowns together without filling their upper saddles.
BANKS = (
    (
        # A higher, narrow saddle connects two low shoulders. Their
        # irregular feet break up the underside of a tall updraft.
        ((-.05, .28, .00), (.68, .16, .50)),
        ((-.43, .39, .04), (.37, .33, .41)),
        ((.15, .49, -.16), (.38, .41, .42)),
        ((.48, .29, .26), (.30, .23, .30)),
        ((-.09, .35, .37), (.29, .25, .30)),
        ((-.30, .22, -.19), (.24, .17, .24)),
        ((.17, .23, .12), (.25, .17, .27)),
    ),
    (
        # Unequal updrafts, with a folded lower shoulder and a soft
        # saddle rather than a full-width opaque slab under the crowns.
        ((-.08, .22, .02), (.82, .21, .53)),
        ((-.42, .49, -.21), (.31, .40, .40)),
        ((-.31, .67, -.23), (.25, .31, .30)),
        ((.00, .40, -.13), (.27, .29, .38)),
        ((.31, .54, .23), (.33, .38, .36)),
        ((.26, .71, .35), (.22, .28, .26)),
        ((.51, .41, .11), (.30, .30, .30)),
        ((.60, .28, -.17), (.28, .21, .28)),
        ((-.19, .30, .40), (.31, .21, .32)),
        ((-.50, .35, .02), (.31, .27, .35)),
    ),
    (
        ((.05, .28, -.10), (.79, .29, .63)),
        ((-.32, .47, .15), (.48, .36, .51)),
        ((.35, .51, -.18), (.45, .42, .48)),
        ((-.43, .30, -.35), (.38, .25, .33)),
        ((.27, .34, .32), (.41, .32, .40)),
    ),
    (
        # A taller leading updraft and a shorter rear updraft overlap in
        # depth. Tie them together above their feet so the lower shoulder
        # can recede without cutting the shaded interior into two banks.
        ((-.43, .29, -.12), (.43, .26, .48)),
        ((-.17, .25, .42), (.36, .21, .35)),
        ((.26, .43, .29), (.38, .36, .39)),
        ((.12, .59, .25), (.25, .27, .27)),
        ((.42, .42, -.39), (.32, .25, .36)),
        ((.49, .43, -.5), (.22, .21, .27)),
        ((.06, .37, -.02), (.52, .16, .43)),
    ),
)


def inside(point, centre, radius):
    return 1.0 - sqrt(sum(((p - c) / r) ** 2 for p, c, r in zip(point, centre, radius)))


def plume_buds(bank, index):
    # Smaller buoyant lobes push out around the upper faces of each
    # established updraft. Their centres stay inside the parent so they
    # add definition at the surface without drilling through the core.
    random = Random(172_423 + index)
    lobes = list(bank)
    for centre, radius in bank:
        if centre[1] < .32 or radius[1] < .27:
            continue
        azimuth = random.random() * tau
        for bud in range(7):
            angle = azimuth + tau * (bud / 7 + random.uniform(-.03, .03))
            up = random.uniform(.10, .87)
            span = sqrt(1.0 - up * up)
            direction = (span * cos(angle), up, span * sin(angle))
            radial = random.uniform(.73, .92)
            size = random.uniform(.31, .49)
            subcentre = tuple(c + r * d * radial for c, r, d in zip(centre, radius, direction))
            subaxes = tuple(r * size * random.uniform(.83, 1.17) for r in radius)
            lobes.append((subcentre, subaxes))
    return lobes


def voxel(profile, x, y, z):
    # Warp in 3D before taking the union. The varying displacement breaks
    # ellipsoidal arcs without cutting the entire crown at one height.
    point = (
        x + .070 * sin(13 * y + 7 * z) + .041 * cos(14 * x - 9 * z)
        + .021 * sin(31 * y - 22 * x + 19 * z),
        y + .049 * sin(11 * x + 9 * z) + .032 * cos(19 * z - 8 * y)
        + .018 * sin(21 * x + 17 * z) * cos(18 * y - 9 * z),
        z + .071 * sin(8 * x - 11 * y) + .032 * cos(17 * z + 6 * x)
        + .025 * cos(21 * z - 19 * x + 22 * y),
    )
    depth = max(inside(point, centre, radius) for centre, radius in profile)
    border = min(1.0 - abs(x), 1.0 - abs(z), 2.0 * (1.0 - y))
    return round(255 * min(1.0, max(0.0, min(depth, border) / .34)))


def rolled_bank_voxel():
    """The connected profile used by the occupied-view interval comparison."""
    rng = Random(625_108)
    lattice = [rng.uniform(-1.0, 1.0) for _ in range(32**3)]

    def mix(a, b, t):
        return a + (b - a) * t

    def smooth(t):
        t = min(1.0, max(0.0, t))
        return t * t * (3.0 - 2.0 * t)

    def noise(x, y, z):
        i, j, k = floor(x), floor(y), floor(z)
        a, b, c = smooth(x - i), smooth(y - j), smooth(z - k)

        def sample(dx, dy, dz):
            return lattice[((k + dz) % 32) * 1024 + ((j + dy) % 32) * 32 + (i + dx) % 32]

        def plane(dz):
            return mix(
                mix(sample(0, 0, dz), sample(1, 0, dz), a),
                mix(sample(0, 1, dz), sample(1, 1, dz), a),
                b,
            )

        return mix(plane(0), plane(1), c)

    def warp(x, y, z, offset):
        a, b = .83 * x + .55 * z, .83 * z - .55 * x
        return (.66 * noise(4.0 * a + offset, 3.8 * y, 4.0 * b)
                + .25 * noise(9.4 * a + offset, 8.0 * y + 4.0, 9.2 * b + 6.0)
                + .09 * noise(20.0 * a + offset, 17.0 * y + 2.0, 20.0 * b + 1.0))

    def sample(profile, x, y, z):
        lower = 1.0 - smooth((y - .14) / .36)
        fold = warp(x, y, z, 2.4)
        point = (x + .16 * warp(x, y, z, 18.0),
                 y + (.14 + .24 * lower) * fold,
                 z + .16 * warp(x, y, z, 11.0))
        fill = .28 + .72 * smooth((y - .085 - .17 * fold) / .25)
        depth = max(inside(point, centre, radius) for centre, radius in profile)
        border = min(1.0 - abs(x), 1.0 - abs(z), 2.0 * (1.0 - y))
        return round(fill * 255 * min(1.0, max(0.0, min(depth, border) / .35)))

    return sample


def connected_body(volume):
    # A warped sliver can drop out between lattice knots. Discard its
    # isolated samples so a coarse mip never turns it into a floating blob.
    origin = volume.index(max(volume))
    pending = [origin]
    body = bytearray(len(volume))
    while pending:
        index = pending.pop()
        if body[index] or not volume[index]:
            continue
        body[index] = volume[index]
        for stride in (1, SIDE, SIDE * SIDE):
            coordinate = index // stride % SIDE
            if coordinate > 0:
                pending.append(index - stride)
            if coordinate + 1 < SIDE:
                pending.append(index + stride)
    return body


def bake():
    atlas = bytearray()
    rolled_bank = rolled_bank_voxel()
    for index, bank in enumerate(BANKS):
        sample = rolled_bank if index == 0 else voxel
        profile = plume_buds(bank, index)
        volume = bytearray(
            sample(profile, 2 * i / (SIDE - 1) - 1, j / (SIDE - 1), 2 * k / (SIDE - 1) - 1)
            for j in range(SIDE)
            for k in range(SIDE)
            for i in range(SIDE)
        )
        atlas.extend(connected_body(volume))
    return atlas


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[1] / "src/field/plume-profiles.bin"
    target.write_bytes(bake())
