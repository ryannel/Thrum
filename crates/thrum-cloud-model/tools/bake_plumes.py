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
        # Unequal updrafts rising out of a broad, softly undulating cumulus base.
        # Keep the crowns rounded well below the box top so distant silhouettes
        # never clip into flat bars.
        ((-.08, .24, .02), (.66, .18, .48)),
        ((-.40, .43, -.18), (.30, .28, .34)),
        ((-.28, .58, -.20), (.23, .22, .25)),
        ((.02, .37, -.10), (.28, .22, .32)),
        ((.29, .46, .20), (.31, .28, .32)),
        ((.24, .61, .29), (.21, .21, .23)),
        ((.46, .35, .09), (.28, .21, .28)),
        ((.50, .25, -.16), (.26, .17, .26)),
        ((-.18, .27, .34), (.30, .18, .28)),
        ((-.46, .31, .05), (.28, .20, .30)),
    ),
    (
        # Asymmetric cumulus cluster with a broad lower body and varied
        # rounded domes instead of a straight diagonal bar or clipped top.
        ((-.04, .24, .02), (.64, .17, .46)),
        ((-.35, .42, .16), (.34, .27, .36)),
        ((-.48, .30, .24), (.26, .19, .29)),
        ((-.52, .26, .04), (.25, .16, .26)),
        ((-.22, .30, .22), (.26, .17, .28)),
        ((-.32, .33, -.24), (.25, .19, .28)),
        ((.02, .41, -.04), (.30, .23, .31)),
        ((.28, .48, -.22), (.32, .29, .30)),
        ((.46, .32, -.30), (.25, .18, .24)),
        ((.32, .28, .18), (.30, .17, .27)),
    ),
    (
        # A taller leading updraft and a shorter rear updraft overlap in
        # depth. Tie them together above their feet so the lower shoulder
        # can recede without cutting the shaded interior into two banks.
        ((-.36, .28, -.08), (.44, .22, .44)),
        ((-.14, .26, .34), (.36, .20, .34)),
        ((.26, .43, .29), (.38, .36, .39)),
        ((.12, .59, .25), (.25, .27, .27)),
        ((.40, .40, -.36), (.32, .24, .34)),
        ((.44, .39, -.42), (.22, .20, .24)),
        ((.56, .32, .22), (.24, .18, .24)),
        ((.06, .37, -.02), (.50, .16, .42)),
    ),
    (
        # A low cumulus shoulder carried along one side of a rising bank.
        # Keep trailing lobes softly rounded and overlapping so distant
        # horizon silhouettes never thin into flat bars or detached squares.
        ((-.36, .38, -.08), (.38, .27, .42)),
        ((-.24, .51, -.16), (.27, .26, .28)),
        ((-.06, .34, -.06), (.36, .22, .36)),
        ((.12, .29, .04), (.36, .20, .32)),
        ((.30, .33, .16), (.32, .19, .26)),
        ((.44, .34, .20), (.26, .17, .22)),
        ((.32, .27, -.14), (.30, .18, .24)),
        ((.46, .26, -.16), (.24, .17, .20)),
    ),
    (
        # Asymmetric bank with a broad multi-lobed cumulus base and staggered
        # rounded towers tapering naturally toward their domes without a
        # pinched neck or flared anvil cap.
        ((-.06, .24, .02), (.62, .17, .48)),
        ((-.42, .26, -.24), (.34, .18, .32)),
        ((-.34, .37, -.24), (.34, .24, .32)),
        ((-.32, .49, -.22), (.26, .20, .26)),
        ((-.28, .58, -.20), (.19, .15, .20)),
        ((-.10, .34, -.06), (.34, .19, .31)),
        ((.12, .39, .14), (.32, .22, .32)),
        ((.26, .48, .24), (.30, .26, .29)),
        ((.42, .56, .18), (.23, .23, .24)),
        ((.46, .29, .34), (.28, .17, .25)),
        ((.34, .27, -.16), (.30, .17, .26)),
        ((-.22, .26, .28), (.29, .16, .25)),
    ),
    (
        # Multi-lobed cumulus bank with distinct staggered domes separated by
        # real vertical saddles (rx >= 0.20, ry >= 0.28 so plume_buds sculpts
        # cauliflower shoulders and recessed pockets) and an attached outer -x
        # tongue that thins continuously into sky before its tip with no specks.
        ((.06, .24, .02), (.44, .16, .36)),
        ((.38, .44, -.04), (.24, .30, .28)),
        ((.34, .60, -.12), (.19, .26, .24)),
        ((.42, .34, .22), (.22, .22, .24)),
        ((-.06, .48, -.08), (.22, .32, .26)),
        ((-.08, .66, -.06), (.18, .26, .22)),
        ((.08, .36, -.28), (.20, .24, .22)),
        ((-.14, .36, .20), (.22, .24, .24)),
        ((.18, .32, .16), (.20, .20, .22)),
        ((-.30, .30, -.14), (.22, .20, .20)),
        ((-.44, .34, -.15), (.22, .15, .15)),
    ),
)


# The leeward shoulder rolls away from the rising field while the
# leading pair keeps the original join and recess. The roll transitions
# across the two updrafts, not in a horizontal plane.
LEEWARDS = (
        ((-.42, .26, -.18), (.34, .18, .32)),
        ((-.30, .36, -.08), (.36, .23, .40)),
        ((-.14, .26, .34), (.34, .18, .32)),
        ((-.12, .39, .14), (.34, .20, .32)),
        ((.20, .45, .24), (.36, .29, .38)),
        ((.22, .60, .22), (.26, .24, .27)),
        ((.40, .34, .34), (.28, .20, .26)),
        ((.36, .40, -.22), (.28, .24, .30)),
        ((.44, .41, -.40), (.24, .20, .24)),
        ((.10, .38, -.08), (.42, .17, .36)),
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
            radial = random.uniform(.56, .74)
            size = random.uniform(.35, .50)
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
    base_floor = .10 + .03 * sin(5.0 * x + 3.0 * z) + .02 * cos(9.0 * z - 7.0 * x)
    base_fade = smooth((y - base_floor) / .09)
    border = min(max(0.0, 1.0 - (x * x + z * z)), 2.0 * (1.0 - y))
    return round(255 * base_fade * min(1.0, max(0.0, min(depth, border) / .34)))


def smooth(t):
    t = min(1.0, max(0.0, t))
    return t * t * (3.0 - 2.0 * t)


def rising_bank_voxel(noise):
    def warp(x, y, z, offset):
        # Nyquist-safe 3D cumulus warp matching rolled_bank_voxel so the 33^3
        # profile resolves multi-scale cauliflower billows without aliasing.
        a, b = .83 * x + .55 * z, .83 * z - .55 * x
        return (.66 * noise(4.0 * a + offset, 3.8 * y, 4.0 * b)
                + .25 * noise(9.4 * a + offset, 8.0 * y + 4.0, 9.2 * b + 6.0)
                + .09 * noise(16.0 * a + offset, 14.0 * y + 2.0, 16.0 * b + 1.0))

    def sample(profile, x, y, z):
        lower = 1.0 - smooth((y - .14) / .36)
        fold = warp(x, y, z, 2.4)
        point = (x + .15 * warp(x, y, z, 18.0),
                 y + (.14 + .22 * lower) * fold,
                 z + .15 * warp(x, y, z, 11.0))
        fill = .28 + .72 * smooth((y - .085 - .17 * fold) / .25)
        depth = max(inside(point, centre, radius) for centre, radius in profile)
        border = min(max(0.0, 1.0 - (x * x + z * z)), 2.0 * (1.0 - y))
        # Use a softer depth ramp (/ 0.60) so the outer shell of the close
        # bank stays in the 128^3 shape_noise cauliflower erosion sweet spot
        # (profile 0.35..0.80) instead of saturating to a smooth 1.0 skin.
        base = fill * 255.0 * min(1.0, max(0.0, min(depth, border) / .60))
        # Monotonically thin the attached outer tongue (-x > 0.18) into the
        # genuinely transmitting regime (T_near ~ 0.30..0.75 across 50-70 px
        # before the tip) while keeping the shaded root solidly attached.
        along = smooth((-x - .18) / .18)
        below = smooth((.72 - y) / .16)
        outside = smooth((.24 - z) / .24)
        taper = along * below * outside
        tip = smooth((-x - .50) / .14)
        scale = (1.0 - .75 * taper) * (1.0 - .85 * taper * tip)
        return round(base * max(0.0, scale))

    return sample


def lattice_noise():
    rng = Random(625_108)
    lattice = [rng.uniform(-1.0, 1.0) for _ in range(32**3)]

    def mix(a, b, t):
        return a + (b - a) * t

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

    return noise


def folded_underside(noise, x, y, z, index):
    # Receding pockets change across the depth as well as along the
    # flank. Bending parallel ridges makes them persist through blue
    # hour, even when the light march resolves the full cloud.
    u = .81 * x + .59 * z
    v = .81 * z - .59 * x
    offset = 4.1 * index
    body = noise(4.0 * u + offset, 6.0 * y + 3.7, 4.4 * v)
    detail = noise(10.3 * u + offset, 12.0 * y + 4.3, 10.1 * v + 5.2)
    variation = .74 * body + .26 * detail
    low = smooth((y - .08) / .18) * (1.0 - smooth((y - .38) / .31))
    edge = smooth((u + .27 + .44 * body) / .85)
    opening = smooth((1.0 + noise(3.0 * v + 8.0, 5.6 * u, 7.3 * y + offset)) / 1.65)
    return y + low * (.10 * variation - .18 * edge * opening)


def rolled_bank_voxel(noise):
    # The connected profile used by the occupied-view interval comparison.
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
        border = min(max(0.0, 1.0 - (x * x + z * z)), 2.0 * (1.0 - y))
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
    noise = lattice_noise()
    rolled_bank = rolled_bank_voxel(noise)
    rising_bank = rising_bank_voxel(noise)
    leewards = plume_buds(LEEWARDS, 3)
    for index, bank in enumerate(BANKS):
        # Retain the lower folds on the rolled profiles in their shared grid.
        sample = {0: rolled_bank, 2: rolled_bank, 5: rolled_bank, 6: rising_bank}.get(index, voxel)
        profile = plume_buds(bank, index)
        def at(x, y, z):
            folded = folded_underside(noise, x, y, z, index)
            if index == 3:
                # Preserve the leading shoulder's two feet and the saddle
                # that joins them. Turn the fold in across the lee, where
                # the lower margin is free to move without breaking the join.
                folded = y + (folded - y) * (1.0 - smooth((x + .10) / .42))
            y = folded
            base = sample(profile, x, y, z)
            if index != 3:
                return base
            share = 1.0 - smooth((x + .16) / .48)
            return round(base * (1.0 - share) + share * rolled_bank(leewards, x, y, z))

        volume = bytearray(
            at(2 * i / (SIDE - 1) - 1, j / (SIDE - 1), 2 * k / (SIDE - 1) - 1)
            for j in range(SIDE)
            for k in range(SIDE)
            for i in range(SIDE)
        )
        atlas.extend(connected_body(volume))
    return atlas


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[1] / "src/field/plume-profiles.bin"
    target.write_bytes(bake())
