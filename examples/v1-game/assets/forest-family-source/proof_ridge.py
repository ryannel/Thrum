"""Generate layered rock silhouettes for the skyline/overlook test, not the family."""

import math

import numpy as np

from bake import Mesh, png, unit

CENTRES = (-174, -276, -405, -560)
X_MIN, X_MAX = -220, 220
Z_RADIUS = 62
TILE = 256


def ridge_height(x, z, layer):
    center = CENTRES[layer]
    phase = (2.1, 4.4, .1, 5.3)[layer]
    # The low notch in the centre keeps sky behind part of each leader.
    # The outer ribs climb different faces at the sides of the view.
    whole = x*.017+phase
    left = math.exp(-((x+44+13*layer)/(31+5*layer))**2)
    right = math.exp(-((x-46-9*layer)/(29+7*layer))**2)
    branch = x+z*.28
    rocks = (.55*math.sin(branch*.103+phase)
             +.26*math.sin(branch*.242+2*phase)
             +.19*math.cos(x*.47-z*.22+phase))
    spine = center+8*math.sin(whole)+4*math.cos(.052*x+phase)
    across = min(1., abs(z-spine)/(42+4*layer))
    section = (1-across*across)**2.4
    peak = 9+4.4*layer+left*(14+10*layer)+right*(8+10*layer)
    teeth = (left+right+.35)*(2.6+layer*.8)*rocks
    h = 3.+section*(peak+teeth)
    if layer == 0:
        # Keep the shallow valley floor under the retained stand's back
        # edge, so a view from above never sees past the terrain.
        t = min(1., max(0., (z-center-48.)/26.))
        apron = .96+.33*math.sin(x*.078)+.21*math.cos(z*.10+x*.04)
        h = h*(1-t*t*(3-2*t))+apron*t*t*(3-2*t)
    return h


def ridge_uv(x, z, i):
    rel_z = min(1., max(0., (z-CENTRES[i]+Z_RADIUS)/(2*Z_RADIUS)))
    return ((x-X_MIN)/(X_MAX-X_MIN), (i*TILE+2+rel_z*(TILE-4))/(4*TILE))


def layer_mesh(output, i):
    center = CENTRES[i]
    mesh = Mesh()

    def v(x, z):
        h = ridge_height(x, z, i)
        normal = unit((ridge_height(x-.4,z,i)-ridge_height(x+.4,z,i), .8,
                       ridge_height(x,z-.4,i)-ridge_height(x,z+.4,i)))
        return (x, h, z), normal, ridge_uv(x, z, i)

    xs = range(X_MIN, X_MAX+1, 2)
    zs = range(center-Z_RADIUS, center+(92 if i == 0 else Z_RADIUS)+1, 2)
    grid = [[v(x, z) for x in xs] for z in zs]
    for upper, lower in zip(grid, grid[1:]):
        for x in range(len(xs)-1):
            for tri in ((upper[x], lower[x], upper[x+1]),
                        (upper[x+1], lower[x], lower[x+1])):
                p, n, uv = zip(*tri)
                mesh.tri(p, uv, n)
    mesh.write(output/'meshes', f'forest-ridge-{i}')


def surface_colour(x, z, h, layer):
    stone = (.43*np.cos(x*.19+z*.33+1.6*np.cos(x*.11-z*.16))
             +.22*np.sin(x*.77-z*.59)
             +.35*np.cos(x*.33+z*.42+5*np.sin(x*.029-z*.084)))
    veins = np.sin(z*.285+h*.42+1.8*np.cos(x*.17+z*.11))
    var = 10*stone+4*veins
    exposed = min(1., max(0., (h-13+7*stone)/(10+5.5*layer)))
    forest = (82+13*layer, 103+11*layer, 79+18*layer)
    rock = (138+5*layer, 141+6*layer, 130+10*layer)
    return [round(a*(1-exposed)+b*exposed+var) for a, b in zip(forest, rock)]+[255]


def bake_ridge(output):
    colours = np.empty((TILE*4, TILE, 4), dtype=np.uint8)
    for layer, center in enumerate(CENTRES):
        layer_mesh(output, layer)
        for y in range(TILE):
            z = center-Z_RADIUS+np.clip((y-1.5)/(TILE-4), 0., 1.)*2*Z_RADIUS
            for i in range(TILE):
                x = X_MIN+(i+.5)*(X_MAX-X_MIN)/TILE
                h = ridge_height(x, z, layer)
                colours[y+layer*TILE, i] = surface_colour(x, z, h, layer)
    png(output/'textures'/'forest-ridge.png', colours)
