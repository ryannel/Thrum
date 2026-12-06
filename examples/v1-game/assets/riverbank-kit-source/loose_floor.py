"""Loose leaf litter, needles and fine gravel above the bank's baked material."""

import math
import random


# Irregular deposits follow the prop aprons and low runnel, leaving bare soil
# between them. The axis lengths are standard deviations in metres.
DUFF = (
    (-2.0, .6, .59, .31, 220), (-1.18, .83, .34, .29, 160),
    (-.63, .22, .42, .24, 130), (-.34, 1.22, .56, .26, 220),
    (.26, .52, .47, .28, 240), (.92, 1.34, .59, .33, 210),
    (1.41, .40, .49, .21, 220), (2.24, .33, .77, .23, 260),
    (3.17, .50, .42, .35, 155), (2.62, -1.08, .73, .36, 185),
    (-2.86, -2.63, .88, .34, 180), (-3.09, -4.13, .52, .46, 155),
    (-3.55, -5.68, .69, .71, 150), (3.76, -2.44, .54, .38, 125),
)
GRAVEL = (
    (-2.59, -.35, .29, .41, 200), (-2.18, .49, .40, .23, 260),
    (-1.41, 1.43, .69, .24, 250), (-.31, .55, .50, .23, 350),
    (.57, 1.07, .50, .18, 245), (1.44, .84, .48, .26, 260),
    (2.60, .70, .69, .22, 385), (3.02, .13, .25, .22, 255),
    (-2.90, -3.49, .47, .34, 200), (-3.40, -5.41, .44, .64, 210),
)

# Matte, damp litter and river grains under the same lighting as the scans.
PIGMENTS = (
    (86, 64, 43), (97, 72, 46), (79, 63, 46), (108, 80, 51),
    (114, 88, 59), (89, 73, 52), (101, 81, 60), (122, 91, 61),
    (85, 79, 69), (106, 98, 84), (76, 78, 71), (92, 88, 79),
    (114, 107, 96), (71, 66, 60), (97, 95, 83), (81, 75, 64),
)


def render_mesh(bank_surface):
    positions, normals, uv, indices = [], [], [], []
    rng = random.Random(330589)

    def fragment(x, z, angle, pigment, points, faces):
        c, s = math.cos(angle), math.sin(angle)
        centre = bank_surface(x, z)
        corners = [(x+c*u-s*v, centre+y, z+s*u+c*v) for u, v, y in points]
        for face in faces:
            a, b, d = (corners[i] for i in face)
            u = tuple(b[i]-a[i] for i in range(3))
            v = tuple(d[i]-a[i] for i in range(3))
            n = (u[1]*v[2]-u[2]*v[1], u[2]*v[0]-u[0]*v[2], u[0]*v[1]-u[1]*v[0])
            length = math.hypot(*n)
            start = len(positions)
            positions.extend((a, b, d))
            normals.extend([tuple(w/length for w in n)] * 3)
            uv.extend([((pigment+.5)/len(PIGMENTS), .5)] * 3)
            indices.extend((i,) for i in range(start, start+3))

    def leaf(x, z, angle):
        # One embedded end, a folded rib, and lifted or curled edges. An
        # asymmetric planform avoids a carpet of identical lens silhouettes.
        l = rng.uniform(.020, .054)
        w = l*rng.uniform(.31, .58)
        h = l*rng.uniform(.20, .48)
        curl = rng.uniform(-.25, .8)
        points = ((-l, 0, -.006), (-.43*l, w*.76, h*.18), (.23*l, w, h*curl),
                  (l, .22*w, h*.42), (.39*l, -.81*w, h*.21), (-.42*l, -w, h*.08),
                  (.07*l, 0, h))
        fragment(x, z, angle, rng.randrange(8), points,
                 [(i, (i+1) % 6, 6) for i in range(6)])

    def needles(x, z, angle):
        for blade in range(rng.randrange(2, 5)):
            l = rng.uniform(.019, .064)
            w = rng.uniform(.0011, .0019)
            h = rng.uniform(.002, .010)
            # Pairs and broken sprays meet near their base, then diverge.
            points = ((0, 0, -.002), (.47*l, w, h*.96), (l, w*.21, h*.59),
                      (.46*l, -w, h*.34), (.47*l, 0, h*1.22))
            fragment(x, z, angle+.19*blade+rng.uniform(-.15, .15), rng.randrange(8),
                     points, [(i, (i+1) % 4, 4) for i in range(4)])

    def grain(x, z, angle):
        r = rng.uniform(.006, .021)
        h = r*rng.uniform(.23, .79)
        w = r*rng.uniform(.54, 1)
        points = ((-r, 0, -h*.29), (-.58*r, w, -h*.33), (.47*r, w*.82, -h*.18),
                  (r, .08*w, -h*.19), (.51*r, -.88*w, -h*.39), (-.53*r, -w, -h*.2),
                  (rng.uniform(-.41, .21)*r, rng.uniform(-.18, .31)*w, h))
        fragment(x, z, angle, rng.randrange(8, 16), points,
                 [(i, (i+1) % 6, 6) for i in range(6)])

    for patches, is_gravel in ((DUFF, False), (GRAVEL, True)):
        for cx, cz, rx, rz, count in patches:
            for _ in range(count):
                x = rng.gauss(cx, rx)
                z = rng.gauss(cz, rz)
                if not (-6.5 < x < 6.5 and -12.5 < z < 3.5):
                    continue
                angle = rng.uniform(0, math.tau)
                if is_gravel:
                    grain(x, z, angle)
                elif rng.random() < .32:
                    leaf(x, z, angle)
                else:
                    needles(x, z, angle)
    return positions, normals, uv, indices
