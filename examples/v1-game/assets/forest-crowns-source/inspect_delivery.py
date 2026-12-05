"""Trace a walking crown restore through the cooked publication, not source vertex order."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import struct

HERE = Path(__file__).resolve().parent
CROWNS = ('close-spruce', 'shoulder-fir')
TARGETS = ('mac-metal', 'chrome-webgpu')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def sections(data, magic):
    ident, version, count, size = struct.unpack_from('<8sIIQ', data)
    require((ident, version, size) == (magic, 1, len(data)), f'bad {magic} header')
    result = {}
    for i in range(count):
        tag, stride, offset, n, reserved = struct.unpack_from('<4sIQQQ', data, 64+i*32)
        require(not reserved and offset % 64 == 0 and offset+stride*n <= len(data),
                f'bad section {tag}')
        result[tag] = (stride, memoryview(data)[offset:offset+stride*n])
    return result


def entries(store):
    head = (store/'HEAD').read_bytes()
    require(head[:8] == b'THRMHEAD' and len(head) == 64
            and struct.unpack_from('<Q', head, 16)[0] == 1, 'not a fresh generation 1 store')
    root = head[24:56].hex()
    manifest = sections(product_path(store, root).read_bytes(), b'THRMMANI')
    names = bytes(manifest[b'STRS'][1])
    table = {}
    for _, digest, size, offset, length, kind, profile in struct.iter_unpack(
            '<Q32sQIHBB8x', manifest[b'ENTR'][1]):
        name = names[offset:offset+length].decode()
        if profile == 0:
            table[name] = (digest.hex(), size, kind)
    return root, table


def product_path(store, digest):
    return store/'cas'/digest[:2]/digest


def sample(data, uv):
    require(data[:12] == b'\xabKTX 20\xbb\r\n\x1a\n', 'missing KTX2 signature')
    vk, _, width, height = struct.unpack_from('<4I', data, 12)
    require(vk == 37, 'the wind texture is not linear RGBA8')
    offset, byte_len, _ = struct.unpack_from('<3Q', data, 80)
    require(byte_len == width*height*4, 'wrong wind base level byte count')
    x, y = [min(n-1, max(0, int(u*n))) for u, n in zip(uv, (width, height))]
    start = offset+4*(y*width+x)
    return [x, y], list(data[start:start+2])


def landmark(mesh, rgba, expected):
    s = sections(mesh, b'THRMMESH')
    occurrences = []
    for p, (_, _, u, v) in zip(struct.iter_unpack('<3f', s[b'POS0'][1]),
                               struct.iter_unpack('<2h2f', s[b'ATR0'][1]), strict=True):
        if math.dist(p, expected['point']) < .00002 and math.dist((u, v), expected['uv']) < .000002:
            occurrences.append((p, (u, v)))
    require(occurrences, f'missing cooked vertex at {expected}')
    (p, uv), *_ = occurrences
    texel, rg = sample(rgba, uv)
    require(rg == expected['rg'], f'{p} at {uv} loads {rg}, expected {expected["rg"]}')
    return {'cooked_point_m': p, 'cooked_uv0': uv, 'texel': texel, 'linear_rg_u8': rg}


def inventory(store, table, names):
    products = {}
    for name in sorted(names):
        digest, n, kind = table[name]
        path = product_path(store, digest)
        require(path.stat().st_size == n, f'{name} has the wrong length')
        products[name] = {'profile': 'portable', 'hash': digest, 'bytes': n,
                          'kind': kind, 'file_sha256': sha(path)}
    return products


def family_names(crown):
    return {
        f'meshes/{crown}-wood', f'meshes/{crown}-cutout', f'meshes/{crown}-geometry',
        f'textures/{crown}-cutout', f'textures/{crown}-cutout-wind',
        f'textures/{crown}-geometry', f'textures/{crown}-geometry-wind',
        'textures/crown-bark', 'textures/crown-wood-wind',
    }


def audit(store, generated, target):
    root, table = entries(store)
    metadata = json.loads((generated/'crown-landmarks.json').read_text())
    report = {'target': target, 'audition_generation_1': root, 'crowns': {}}
    generated_paths = [p for p in generated.rglob('*') if p.is_file()]
    report['staged_sources'] = {p.relative_to(generated).as_posix(): {'bytes': p.stat().st_size,
                                'sha256': sha(p)} for p in sorted(generated_paths)}
    report['editable_sources'] = {
        n: {'bytes': (HERE/n).stat().st_size, 'sha256': sha(HERE/n)}
        for n in ('bake.py', 'crowns.json', 'walking-stand.patch')}
    for crown in CROWNS:
        restored = metadata[crown]
        proof = {}
        products = inventory(store, table, family_names(crown))

        def load(name):
            digest, _, _ = table[name]
            return product_path(store, digest).read_bytes()

        bounds = {}
        for landmark_name, arms in restored['landmarks'].items():
            proof[landmark_name] = {}
            for part, expected in arms.items():
                mask = 'crown-wood-wind' if part == 'wood' else f'{crown}-{part}-wind'
                proof[landmark_name][part] = landmark(load(f'meshes/{crown}-{part}'),
                                                      load(f'textures/{mask}'), expected)
        for part in ('wood', 'cutout', 'geometry'):
            mesh = sections(load(f'meshes/{crown}-{part}'), b'THRMMESH')
            meta = struct.unpack_from('<3fI3fI', mesh[b'META'][1])
            bounds[part] = [meta[:3], meta[4:7]]
            require(meta[7]//3 == restored['mesh_triangles'][part], f'{crown} {part}: lost triangles')
        require(bounds['wood'][0][1] == 0 and math.isclose(bounds['wood'][1][1],
                restored['height_m'], abs_tol=.02), f'{crown}: changed height or root plane')
        for tip in ('lower-bough-tip', 'side-bough-tip'):
            cut, full = (proof[tip][part] for part in ('cutout', 'geometry'))
            require(cut['linear_rg_u8'] == full['linear_rg_u8'], f'{crown} {tip}: unmatched weights')
            require(math.dist(cut['cooked_point_m'], full['cooked_point_m']) < 1.,
                    f'{crown} {tip}: cutout projection no longer lies in its authored bough')
        a = proof['lower-bough-tip']['cutout']['linear_rg_u8']
        b = proof['side-bough-tip']['cutout']['linear_rg_u8']
        require(abs(a[1]-b[1]) > 50, f'{crown}: lost distinct tip weights')
        report['crowns'][crown] = {'pivot_m': restored['pivot_m'], 'height_m': restored['height_m'],
                                   'triangles': restored['mesh_triangles'], 'bounds_m': bounds,
                                   'products': products, 'samples': proof}
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('store', type=Path)
    parser.add_argument('generated', type=Path)
    parser.add_argument('target', choices=TARGETS)
    args = parser.parse_args()
    print(json.dumps(audit(args.store, args.generated, args.target), indent=2))


if __name__ == '__main__':
    main()
