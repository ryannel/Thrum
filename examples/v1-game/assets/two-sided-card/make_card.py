#!/usr/bin/env python3
"""Write VEGETATION WP9's generated white cards and their textures into OUTPUT.

The cards match the cooked-view Metal case in
crates/thrum-asset-gpu/tests/cooked_view_gpu/two_sided.rs: two triangles over
x in [-0.5, 0.5], y in [0.2, 1.2], z = 0, front +Z, with smooth vertex normals
(-0.680, 0, 0.733) on the -X edge and (0.680, 0, 0.733) on the +X edge.
card_rear reverses the winding and negates the normals; card_flat has +Z normals.
"""
import json
from pathlib import Path
import struct
import sys
import zlib

SLOPE = (-0.680, 0.0, 0.733)
POSITIONS = ((-0.5, 0.2, 0.0), (0.5, 0.2, 0.0), (0.5, 1.2, 0.0), (-0.5, 1.2, 0.0))
UVS = ((0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0))


def card(directory, name, left, right, reversed_):
    normals = (left, right, right, left)
    indices = (0, 2, 1, 0, 3, 2) if reversed_ else (0, 1, 2, 0, 2, 3)
    data = b''.join(struct.pack('<3f', *p) for p in POSITIONS)
    data += b''.join(struct.pack('<3f', *n) for n in normals)
    data += b''.join(struct.pack('<2f', *uv) for uv in UVS)
    data += struct.pack('<6I', *indices)
    gltf = {
        'asset': {'version': '2.0'}, 'scene': 0, 'scenes': [{'nodes': [0]}], 'nodes': [{'mesh': 0}],
        'meshes': [{'primitives': [{'attributes': {'POSITION': 0, 'NORMAL': 1, 'TEXCOORD_0': 2}, 'indices': 3}]}],
        'buffers': [{'uri': f'{name}.bin', 'byteLength': len(data)}],
        'bufferViews': [{'buffer': 0, 'byteOffset': 0, 'byteLength': 48},
                        {'buffer': 0, 'byteOffset': 48, 'byteLength': 48},
                        {'buffer': 0, 'byteOffset': 96, 'byteLength': 32},
                        {'buffer': 0, 'byteOffset': 128, 'byteLength': 24}],
        'accessors': [{'bufferView': 0, 'componentType': 5126, 'count': 4, 'type': 'VEC3',
                       'min': [-0.5, 0.2, 0.0], 'max': [0.5, 1.2, 0.0]},
                      {'bufferView': 1, 'componentType': 5126, 'count': 4, 'type': 'VEC3'},
                      {'bufferView': 2, 'componentType': 5126, 'count': 4, 'type': 'VEC2'},
                      {'bufferView': 3, 'componentType': 5125, 'count': 6, 'type': 'SCALAR'}],
    }
    (directory / f'{name}.bin').write_bytes(data)
    (directory / f'{name}.gltf').write_text(json.dumps(gltf, separators=(',', ':')))


def png(path, size, rgb):
    row = b'\x00' + bytes(rgb) * size
    chunk = lambda kind, body: (struct.pack('>I', len(body)) + kind + body
                                + struct.pack('>I', zlib.crc32(kind + body) & 0xffffffff))
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', size, size, 8, 2, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(row * size)) + chunk(b'IEND', b''))


def main(output):
    meshes, textures = output / 'meshes', output / 'textures'
    meshes.mkdir(parents=True, exist_ok=True)
    textures.mkdir(parents=True, exist_ok=True)
    mirror = (-SLOPE[0], SLOPE[1], SLOPE[2])
    card(meshes, 'card', SLOPE, mirror, False)
    card(meshes, 'card_rear', tuple(-x for x in SLOPE), tuple(-x for x in mirror), True)
    card(meshes, 'card_flat', (0.0, 0.0, 1.0), (0.0, 0.0, 1.0), False)
    png(textures / 'white.png', 8, (235, 235, 235))
    # A still card: no stem or tip motion.
    png(textures / 'still.linear.png', 8, (0, 0, 0))


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(Path(sys.argv[1]))
