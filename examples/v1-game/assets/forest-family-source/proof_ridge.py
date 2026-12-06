"""Small, deterministic mountain backdrop for the skyline/overlook proof only."""

import math

import numpy as np

from bake import Mesh, png, unit


def mountain(x, z, layer):
    ridge_axes = (-196., -299., -421., -581.)
    summit_phases = (2.1, 4.4, .1, 5.3)
    ridge_base = ridge_axes[layer]
    phase = summit_phases[layer]
    # Ridge shoulders overlaid with shorter, much shallower gullies. The
    # asymmetric crossing ridges put sky and mountain behind the same crowns.
    center = ridge_base+20*math.sin(x*.021+phase)+11*math.sin(x*.045+phase)
    width = 32.+12*layer
    ridge = math.exp(-((z-center)/width)**2)
    folds = .78+.25*math.sin(x*.031+phase)+.16*math.cos(x*.059+phase)
    detail = 3.2*math.sin(.108*x-.065*z+phase) + 2.1*math.cos(.084*z+.092*x)
    return 3.+ridge*((39.+26*layer)*folds+detail)


def bake_ridge(output):
    for layer, center in enumerate((-196, -299, -421, -581)):
        mesh = Mesh()

        def v(x, z):
            h = mountain(x, z, layer)
            normal = unit((mountain(x-.5,z,layer)-mountain(x+.5,z,layer), 1.,
                           mountain(x,z-.5,layer)-mountain(x,z+.5,layer)))
            # The higher ridges expose more rock, with cool distant slopes.
            uv = min(.99, max(.01, (h-10)/(42+24*layer))), (layer+.5)/4
            return (x, h, z), normal, uv

        xs = range(-196, 197, 4)
        zs = range(center-76, center+77, 4)
        grid = [[v(x, z) for x in xs] for z in zs]
        for upper, lower in zip(grid, grid[1:]):
            for x in range(len(xs)-1):
                for tri in ((upper[x], lower[x], upper[x+1]),
                            (upper[x+1], lower[x], lower[x+1])):
                    p, n, uv = zip(*tri)
                    mesh.tri(p, uv, n)
        mesh.write(output/'meshes', f'forest-ridge-{layer}')
    colours = np.empty((32, 32, 4), dtype=np.uint8)
    for row in range(32):
        layer = row//8
        coat = (75+9*layer, 88+9*layer, 72+17*layer)
        rock = (114+7*layer, 119+6*layer, 111+12*layer)
        for i in range(32):
            t = (i/31)**2.1
            colours[row, i] = [round(a*(1-t)+b*t) for a, b in zip(coat, rock)]+[255]
    png(output/'textures'/'forest-ridge.png', colours)
