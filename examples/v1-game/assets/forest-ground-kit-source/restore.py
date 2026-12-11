"""Restore the forest ground kit and its audition patch in clean staging, cook it, and check the pins.

python3 restore.py --library <asset-library> --cooker target/release/thrum-cook \
    --target mac-metal|chrome-webgpu --output <new empty folder> [--candidate]

Verifies every pinned scan in the asset library, runs the three Blender recipes (materials, cover,
patch), stages the source with the proof-context trees from `assets/vegetation`, cooks it, writes the
kit descriptor (`descriptor.json`) and the restore receipt (`restore.json`), and requires the receipt to
equal the selected target pin in `ground-kit-pins.json` unless `--candidate` is given.
"""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ASSETS = HERE.parent
sys.path.insert(0, str(ASSETS/'forest-crowns-source'))
from inspect_delivery import entries, inventory, product_path, require, sample, sections  # noqa: E402

TARGETS = ('mac-metal', 'chrome-webgpu')
PINS = HERE/'ground-kit-pins.json'
SCENE = ASSETS/'vegetation'/'ground-kit.json'
CONTEXT = {
    'meshes': ('conifer-wood', 'conifer-sprays'),
    'textures': ('bark.png', 'spray.cutout.png', 'wind.linear.png', 'cutout-wind.linear.png'),
}


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def run(cmd):
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE='1')
    subprocess.run([str(x) for x in cmd], check=True, env=env, stdout=subprocess.DEVNULL)


def blender(args, script, *tail):
    run([args.blender, '--background', '--factory-startup', '--python-exit-code', '1',
         '--python', HERE/script, '--', *tail])


def verify_inputs(library):
    kit = json.loads((HERE/'inputs.json').read_text())
    for name, material in kit['materials'].items():
        require(material['licence'] == 'CC0-1.0', f'{name}: not CC0')
        for role, item in material['inputs'].items():
            path = library/item['path']
            require(path.stat().st_size == item['bytes'] and sha(path) == item['sha256'],
                    f'{name} {role}: {path} differs from its pin')
    return kit


def stage(kit_out, patch_out, source):
    for group in ('meshes', 'textures'):
        (source/group).mkdir(parents=True)
        for folder in (kit_out, patch_out):
            for path in sorted((folder/group).glob('*')):
                require(not (source/group/path.name).exists(), f'two products named {path.name}')
                shutil.copyfile(path, source/group/path.name)
    for stem in CONTEXT['meshes']:
        for suffix in ('.gltf', '.bin'):
            shutil.copyfile(ASSETS/'vegetation'/'meshes'/f'{stem}{suffix}', source/'meshes'/f'{stem}{suffix}')
    for name in CONTEXT['textures']:
        shutil.copyfile(ASSETS/'vegetation'/'textures'/name, source/'textures'/name)


def mask_landmarks(store, table, form):
    """The lowest and highest cooked vertex of a form and the mask texel each loads."""
    mesh = product_path(store, table[f'meshes/{form}'][0]).read_bytes()
    mask = product_path(store, table[f'textures/{form}-wind'][0]).read_bytes()
    s = sections(mesh, b'THRMMESH')
    points = list(struct.iter_unpack('<3f', s[b'POS0'][1]))
    uvs = [(u, v) for _, _, u, v in struct.iter_unpack('<2h2f', s[b'ATR0'][1])]
    low = min(range(len(points)), key=lambda i: (points[i][1], i))
    high = max(range(len(points)), key=lambda i: (points[i][1], -i))
    result = {}
    for label, i in (('root', low), ('tip', high)):
        texel, rg = sample(mask, uvs[i])
        result[label] = {'cooked_point_m': [round(c, 5) for c in points[i]],
                         'cooked_uv0': [round(c, 6) for c in uvs[i]], 'texel': texel, 'linear_rg_u8': rg}
    return result


def descriptor(kit, kit_out, patch_out, store, table):
    cover = json.loads((kit_out/'cover.json').read_text())
    planted = json.loads((patch_out/'patch.json').read_text())['cover']
    materials = {}
    for name, material in kit['materials'].items():
        stats = json.loads((kit_out/f'{name}.json').read_text())
        materials[name] = {
            'source': {'asset': material['asset'], 'page': material['page'], 'author': material['author'],
                       'licence': material['licence']},
            'products': {'colour': f'textures/{name}-colour', 'surface': f'textures/{name}-surface'},
            'surface_channels': 'R,G normal X,Y (+Y along +V); B height; A roughness',
            'repeat_m': stats['repeat_m'], 'texel_m': stats['texel_m'], 'size_px': stats['size_px'],
            'albedo_linear_mean': stats['albedo_linear_mean'], 'roughness_mean': stats['roughness_mean'],
        }
    forms = {}
    for name, shape in cover.items():
        marks = mask_landmarks(store, table, name)
        static = all(r['tip_max'] == 0 for r in shape['regions'])
        root, tip = marks['root']['linear_rg_u8'], marks['tip']['linear_rg_u8']
        require(root == [0, 0], f'{name}: the mask root loads {root}')
        require(static or (tip[0] > 0 and tip[1] > 0), f'{name}: the mask tip loads {tip}')
        forms[name] = {
            'mesh': f'meshes/{name}', 'texture': f'textures/{name}', 'mask': f'textures/{name}-wind',
            'licence': 'MIT (original Thrum geometry)', 'materials': shape['materials'],
            'root_material': shape['root_material'], 'height_m': shape['height_m'],
            'footprint_radius_m': shape['footprint_radius_m'], 'triangles': shape['triangles'],
            'wind': 'static' if static else 'stem and tip', 'mask_landmarks': marks,
            'auditioned_density_per_m2': planted[name]['auditioned_density_per_m2'],
            'auditioned_instances': planted[name]['instances'],
        }
    return {'schema': 1, 'kit': 'forest-ground-kit', 'materials': materials, 'forms': forms,
            'mask_convention': 'linear RGBA8 at UV0: R stem sway, G tip motion, both zero at the root'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--blender', default='/opt/homebrew/bin/blender')
    parser.add_argument('--library', type=Path, default=Path('/Users/ryannel/Workspace/asset-library'))
    parser.add_argument('--cooker', type=Path, required=True)
    parser.add_argument('--target', choices=TARGETS, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--candidate', action='store_true', help='write an unselected candidate receipt')
    args = parser.parse_args()
    folder = args.output.resolve()
    folder.mkdir()
    kit = verify_inputs(args.library)
    kit_out, patch_out, source, store = (folder/n for n in ('kit', 'patch', 'source', 'store'))
    blender(args, 'materials.py', args.library, kit_out)
    blender(args, 'cover.py', kit_out, kit_out)
    scene = folder/'ground-kit.json'
    blender(args, 'patch.py', kit_out, patch_out, scene)
    stage(kit_out, patch_out, source)
    run([args.cooker.resolve(), 'cook', source, store])
    root, table = entries(store)
    record = descriptor(kit, kit_out, patch_out, store, table)
    (folder/'descriptor.json').write_text(json.dumps(record, indent=1)+'\n')
    receipt = {
        'target': args.target, 'root': root, 'scene_sha256': sha(scene),
        'descriptor_sha256': sha(folder/'descriptor.json'),
        'products': inventory(store, table, table),
    }
    receipt = json.loads(json.dumps(receipt, allow_nan=False))
    (folder/'restore.json').write_text(json.dumps(receipt, indent=1)+'\n')
    if args.candidate:
        print(f'CANDIDATE {args.target}: {root}')
        return
    pins = json.loads(PINS.read_text())
    require(sha(scene) == sha(SCENE), 'the regenerated audition scene differs from assets/vegetation')
    require(receipt == {**pins['portable'], 'target': args.target, **pins['targets'][args.target]},
            'clean restore differs from the selected target pin')
    require(record == pins['descriptor'], 'regenerated descriptor differs from the pinned descriptor')
    print(f'PASS {args.target}: {root}')


if __name__ == '__main__':
    main()
