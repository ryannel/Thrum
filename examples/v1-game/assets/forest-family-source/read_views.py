"""Validate the portable cooked atlas pair and reconstruct a texel's surface."""

from pathlib import Path
import struct
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent/'forest-crowns-source'))
from inspect_delivery import entries, inventory, product_path, require


def read_product(store, table, name):
    address, length, _ = table[name]
    data = product_path(store, address).read_bytes()
    require(len(data) == length, f'{name}: incorrect product length')
    return data


def rgba8(blob, format_code):
    require(blob[:12] == b'\xabKTX 20\xbb\r\n\x1a\n', 'expected a KTX2 texture')
    code, _, w, h = struct.unpack_from('<4I', blob, 12)
    start, n, raw = struct.unpack_from('<3Q', blob, 80)
    require(code == format_code and n == raw == 4*w*h and start+n <= len(blob),
            'texture is not the expected portable RGBA8 base level')
    return w, h, memoryview(blob)[start:start+n]


def atlas_pair(store, table, name, size):
    colour = rgba8(read_product(store, table, f'textures/{name}-views'), 43)
    data = rgba8(read_product(store, table, f'textures/{name}-view-data'), 37)
    require(colour[:2] == data[:2] == tuple(size), f'{name}: incorrect atlas dimensions')
    return colour, data


def texel(texture, xy):
    w, h, raw = texture
    x, y = xy
    require(0 <= x < w and 0 <= y < h, 'texel outside atlas')
    offset = 4*(y*w+x)
    return list(raw[offset:offset+4])


def surface(view, pivot, xy, data):
    import math
    x, y, w, h = view['tile']
    width, height = view['extent_m']
    px, py = xy
    a = ((px+.5-x)/w-.5)*width
    b = (.5-(py+.5-y)/h)*height
    near, far = view['depth_m']
    d = near+(far-near)*data[3]/255
    pos = [p+a*r+b*u-d*e for p, r, u, e in zip(pivot, view['right'], view['up'], view['direction'])]
    normal = [c/127.5-1 for c in data[:3]]
    length = math.hypot(*normal)
    require(.98 < length < 1.02, 'covered texel lacks a unit normal')
    return pos, [c/length for c in normal]


def audit_view(view, pivot, colour, data):
    import math
    lm = view['landmarks']
    xy, gap = lm['covered_texel'], lm['gap_texel']
    depth_normal = texel(data, xy)
    require(texel(colour, xy)[3] == 255 and texel(colour, gap)[3] == 0,
            'lost bough or filled gap at the master landmarks')
    pos, normal = surface(view, pivot, xy, depth_normal)
    error = math.dist(pos, lm['master_front_m'])
    require(error < (view['depth_m'][1]-view['depth_m'][0])/(2*255)+.0001,
            'point does not match the first-hit master depth')
    require(math.dist(pos, lm['master_behind_m']) > .045,
            'point follows the rear bough instead of preserving frontmost depth')
    outward = sum(a*b for a, b in zip(normal, view['direction']))
    require(outward > .49, 'decoded normal points inward')
    return {**lm, 'atlas_colour_srgba8': texel(colour, xy), 'atlas_data_rgba8': depth_normal,
            'decoded_front_m': pos, 'front_error_m': error, 'decoded_normal': normal,
            'normal_dot_eye': outward, 'gap_coverage_u8': texel(colour, gap)[3]}
