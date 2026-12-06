"""Reproduce the exact forest family in clean staging, then build its T2 proof inputs."""

import argparse
from collections import Counter
import json
from pathlib import Path
import math
import os
import shutil
import struct
import subprocess
import sys

from read_views import atlas_pair, audit_view, entries, inventory, read_product, require
from inspect_delivery import CROWNS, TARGETS, audit, landmark, sections, sha

HERE = Path(__file__).resolve().parent
WALK = HERE.parent/'forest-crowns-source'
SELECTION = HERE/'family-pins.json'


def run(cmd, **kwargs):
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE='1')
    subprocess.run([str(x) for x in cmd], check=True, env=env, **kwargs)


def blender(args, script, *tail):
    run([args.blender, '--background', '--factory-startup', '--threads', '1',
         '--python-exit-code', '1', '--python', HERE/script, '--', *tail])


def copy_products(source, dest):
    for group in ('meshes', 'textures'):
        for path in (source/group).glob('*'):
            new = dest/group/path.name
            require(not new.exists(), f'family would replace an earlier source: {new.name}')
            shutil.copyfile(path, new)


def store_products(store):
    root, table = entries(store)
    return root, table, inventory(store, table, table)


def stem_landmark(source, crown, wood, mask):
    """The authored trunk ring at 60% height, first radial seam corner."""
    path = source/'meshes'/f'{crown}-wood.bin'
    doc = json.loads(path.with_suffix('.gltf').read_text())
    blob = path.read_bytes()
    attrs = [blob[v['byteOffset']:v['byteOffset']+v['byteLength']] for v in doc['bufferViews']]
    vy = .032+.935*15/25
    points = [p for p, uv in zip(struct.iter_unpack('<3f', attrs[0]), struct.iter_unpack('<2f', attrs[2]))
              if math.dist(uv, (.002, vy)) < 1e-6]
    require(len(points) == 1, f'{crown}: lost the authored 60%-height stem ring')
    # The trunk's linear ramp uses v in texel rows, not continuous metres.
    red = round(15*.88*max(0., (int(vy*256)/255-.035)/.93)**1.3)*17
    return landmark(wood, mask, {'point': points[0], 'uv': [.002, vy], 'rg': [red, 0]})


def check_table(family):
    triangles, views = family['triangles'], family['views']
    require(len(views) == 18 and len(triangles) == 32, 'incomplete octahedron')
    edges = Counter(tuple(sorted((a, b))) for tri in triangles for a, b in zip(tri, tri[1:]+tri[:1]))
    require(len(edges) == 48 and set(edges.values()) == {2}, 'unclosed octahedral seams')
    require({v for t in triangles for v in t} == set(range(18)), 'unused view in the octahedron')
    w, h = family['atlas_extent_px']
    boxes = []
    for view in views:
        axes = [view[key] for key in ('right', 'up', 'direction')]
        for i, a in enumerate(axes):
            for j, b in enumerate(axes):
                require(abs(sum(x*y for x, y in zip(a, b))-(i == j)) < 1e-6,
                        'view frame is not orthonormal')
        x, y, dx, dy = view['tile']
        require(x >= 0 and y >= 0 and x+dx <= w and y+dy <= h, 'bad atlas rectangle')
        require(not any(x < b and y < c and a < x+dx and d < y+dy for a, d, b, c in boxes),
                'view rectangles overlap')
        boxes.append((x, y, x+dx, y+dy))


def audit_reduced(store, table, name, original, samples, selection):
    key = f'meshes/{name}-reduced'
    reduced = read_product(store, table, key)
    mask = read_product(store, table, f'textures/{name}-geometry-wind')
    count, = struct.unpack_from('<I', sections(reduced, b'THRMMESH')[b'META'][1], 28)
    require(count//3 == selection['triangles'] and selection['compared_to'] == original,
            f'{name}: reduced crown triangle count changed')
    reduced_samples = {n: landmark(reduced, mask, arms['geometry'])
                       for n, arms in samples.items() if 'geometry' in arms}
    return {'product': key, 'mask': f'textures/{name}-geometry-wind',
            'triangles': count//3, 'tip_samples': reduced_samples}


def audit_family(folder, walking, atlas_file, old, target, *, candidate):
    store = folder/'store'
    root, table, products = store_products(store)
    metadata = json.loads(atlas_file.read_text())
    reference = HERE/'crown-views.json'
    if not candidate:
        require(atlas_file.read_bytes() == reference.read_bytes(),
                'regenerated frame, atlas tile or bough landmark differs from the selected table')
    report = audit(store, walking, target)['crowns']
    reduced = json.loads((folder/'reduced-inventory.json').read_text())
    result = {}
    for crown in CROWNS:
        family = metadata[crown]
        check_table(family)
        meshes = report[crown]
        mesh = read_product(store, table, f'meshes/{crown}-wood')
        mask = read_product(store, table, 'textures/crown-wood-wind')
        meshes['samples']['stem'] = {'wood': stem_landmark(walking, crown, mesh, mask)}
        colour, data = atlas_pair(store, table, crown, family['atlas_extent_px'])
        proof = {v['label']: audit_view(v, family['pivot_m'], colour, data) for v in family['views']
                 if 'label' in v}
        meshes['atlas_landmarks'] = proof
        meshes['atlas_products'] = {name: products[name]
                                    for name in (f'textures/{crown}-views', f'textures/{crown}-view-data')}
        require(meshes['products'] == old['crowns'][crown]['products'],
                f'{crown}: WP4 products changed while adding the far family')
        authored = json.loads((walking/'crown-landmarks.json').read_text())[crown]
        meshes['reduced'] = audit_reduced(store, table, crown, meshes['triangles']['geometry'],
                                           authored['landmarks'], reduced[crown])
        result[crown] = meshes
    fern_mesh = read_product(store, table, 'meshes/woodland-fern')
    fern_mask = read_product(store, table, 'textures/woodland-fern-wind')
    samples = json.loads((folder/'fern-landmarks.json').read_text())
    fern = {name: landmark(fern_mesh, fern_mask, lm) for name, lm in samples.items()}
    for product in products:
        require(products[product]['bytes'] > 0, f'empty product {product}')
    return {'target': target, 'root': root, 'previous_walking_root': old['audition_generation_1'],
            'crown_views_sha256': sha(atlas_file), 'crowns': result, 'fern_samples': fern,
            'portable_products': products}


def write(path, data):
    path.write_text(json.dumps(data, indent=2, allow_nan=False)+'\n')


def cook(args, source, store):
    run([args.cooker, 'cook', source, store])


def stage(args):
    folder = args.output.resolve()
    folder.mkdir()
    run([sys.executable, '-B', WALK/'restore.py', '--checkpoint', args.checkpoint, '--cooker',
         args.cooker, '--blender', args.blender, '--target', args.target, '--output', folder/'walking'])
    walking = folder/'walking'/'delivery'
    old = json.loads((folder/'walking'/'restore.json').read_text())
    source = folder/'source'
    shutil.copytree(folder/'walking'/'source', source)
    views = folder/'views'
    blender(args, 'bake_views.py', walking, views)
    for path in (views/'textures').iterdir():
        shutil.copyfile(path, source/'textures'/path.name)
    fern = folder/'fern'
    for name in ('meshes', 'textures'):
        (fern/name).mkdir(parents=True, exist_ok=True)
    blender(args, 'proof_mesh.py', '--fern', fern)
    copy_products(fern, source)
    shutil.copyfile(fern/'fern-landmarks.json', folder/'fern-landmarks.json')
    blender(args, 'proof_mesh.py', '--reduce', walking, '--output', source)
    shutil.copyfile(source/'reduced-inventory.json', folder/'reduced-inventory.json')
    atlas_file = folder/'crown-views.json'
    shutil.copyfile(views/'crown-views.json', atlas_file)
    cook(args, source, folder/'store')
    receipt = audit_family(folder, walking, atlas_file, old, args.target, candidate=args.candidate)
    if args.proof:
        proof = folder/'proof-source'
        shutil.copytree(source, proof)
        blender(args, 'proof_mesh.py', '--views', atlas_file, '--store', folder/'store', '--output', proof)
        cook(args, proof, folder/'proof-store')
        proof_root, _, proof_products = store_products(folder/'proof-store')
        require(all(proof_products[name] == pin for name, pin in receipt['portable_products'].items()),
                'T2 expansion changed the delivered family')
        receipt['proof'] = {'root': proof_root, 'added': {name: value for name, value in proof_products.items()
                                                        if name not in receipt['portable_products']}}
    receipt = json.loads(json.dumps(receipt, allow_nan=False))
    if not args.candidate:
        reference = json.loads(SELECTION.read_text())
        record = {**reference['portable'], 'target': args.target,
                  **reference['targets'][args.target]}
        if not args.proof:
            record.pop('proof', None)
        require(receipt == record, 'clean restore differs from selected target descriptor')
    write(folder/'restore.json', receipt)
    if not args.candidate:
        print(f'PASS {args.target}: {receipt["root"]}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--blender', default='/opt/homebrew/bin/blender')
    parser.add_argument('--checkpoint', type=Path, required=True)
    parser.add_argument('--cooker', type=Path, required=True)
    parser.add_argument('--target', choices=TARGETS, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--proof', action='store_true', help='also restore the validation-only T2 adapter meshes')
    parser.add_argument('--candidate', action='store_true', help='produce an unselected candidate descriptor')
    stage(parser.parse_args())


if __name__ == '__main__':
    main()
