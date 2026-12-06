"""Strictly restore a version-2 walking publication for the retained grove."""

import argparse
import json
import math
import os
from pathlib import Path
import struct
import subprocess

from inspect_delivery import HERE, TARGETS, audit, entries, inventory, product_path, require, sections, sha
from restore import BASE_ASSETS, cook_delivery

GROVE = '34c61cd0c62e26dce97da85fdd1f717a7bcb3782'
GROVE_INPUTS = (
    f'{BASE_ASSETS}/plantings.json',
    'examples/v1-game/src/vegetation.rs',
    'crates/thrum-asset-gpu/src/lib.rs',
    'examples/v1-game/routes/moving-v1.json',
    'scripts/prove_vegetation_stand.py',
)
SOURCES = ('crowns.json', 'bake.py', 'bake_walk_v2.py', 'shoulder-fir-v2.json',
           'restore.py', 'restore_walk_v2.py', 'inspect_delivery.py')


def grove_inputs(checkpoint):
    actual = subprocess.check_output(['git', '-C', checkpoint, 'rev-parse', 'HEAD'], text=True).strip()
    require(actual == GROVE, f'audition requires the exact grove at {GROVE}')
    subprocess.run(['git', '-C', checkpoint, 'diff', '--quiet', 'HEAD', '--', *GROVE_INPUTS],
                   check=True)
    return {path: sha(checkpoint/path) for path in GROVE_INPUTS}


def inspect_fork(store, table, generated, fir):
    metadata = json.loads((generated/'crown-landmarks.json').read_text())['shoulder-fir']
    fork = metadata['fork']
    def positions(part):
        mesh = product_path(store, table[f'meshes/shoulder-fir-{part}'][0]).read_bytes()
        return list(struct.iter_unpack('<3f', sections(mesh, b'THRMMESH')[b'POS0'][1]))

    wood = positions('wood')
    for p in (fork['stem_join_m'], fork['junction_m'],
              *(limb['end_m'] for limb in fork['limbs'].values())):
        require(min(math.dist(v, p) for v in wood) < .12, f'missing wood near fork {p}')

    foliage = {part: positions(part) for part in ('geometry', 'cutout')}
    compared = {}
    for label, limb in fork['limbs'].items():
        vertices = [fir['samples'][label][part]['cooked_point_m'] for part in foliage]
        distance = math.dist(*vertices)
        require(distance < .26, f'{label} is displaced between representations')
        # Tip samples can sit outside the central woody axis. Also check that
        # both foliage streams actually surround two stations along that axis.
        samples = []
        for point in limb['stations_m']:
            offsets = {part: min(math.dist(v, point) for v in stream)
                       for part, stream in foliage.items()}
            for part, offset in offsets.items():
                require(offset < .23, f'{label}: {part} misses bough station {point}')
            samples.append(offsets)
        compared[label] = {'tip_pair_separation_m': distance, 'station_offsets_m': samples}
    require(math.dist(*(limb['end_m'] for limb in fork['limbs'].values())) > 1.,
            'limbs no longer separate in space')
    bounds = fir['bounds_m']
    extent_difference = max(abs(a-b)
                            for c, g in zip(bounds['cutout'], bounds['geometry'])
                            for a, b in zip(c, g))
    require(extent_difference < .35, 'cutout and geometry occupy different crown extents')
    return {'axes_m': fork, 'measured_m': compared, 'bounds_max_difference_m': extent_difference}


def audit_publication(store, generated, target, grove):
    receipt = audit(store, generated, target)
    # Normalize tuples from the packed mesh reader to the JSON pin shape.
    receipt = json.loads(json.dumps(receipt))
    _, table = entries(store)
    old = json.loads((HERE/'walking-crown-pins.json').read_text())['portable_delivery']
    require(receipt['crowns']['close-spruce'] == old['crowns']['close-spruce'],
            'WP4 close spruce or shared bark changed')
    fir = receipt['crowns']['shoulder-fir']
    receipt['fork'] = inspect_fork(store, table, generated, fir)
    receipt['editable_sources'] = {name: sha(HERE/name) for name in SOURCES}
    receipt['grove'] = {'revision': GROVE, 'input_sha256': grove}
    receipt['publication'] = inventory(store, table, table)
    return receipt


def restore(args):
    inputs = grove_inputs(args.checkpoint)
    folder = args.output.resolve()
    folder.mkdir()
    generated = folder/'delivery'
    subprocess.run([args.blender, '--background', '--factory-startup', '--threads', '1',
                    '--python-exit-code', '1', '--python', HERE/'bake_walk_v2.py', '--', generated],
                   check=True, env=os.environ | {'PYTHONDONTWRITEBYTECODE': '1'})
    store = cook_delivery(folder, generated, args.checkpoint, args.cooker)
    receipt = audit_publication(store, generated, args.target, inputs)
    root = receipt['audition_generation_1']
    if not args.candidate:
        pins = json.loads((HERE/'walking-crown-v2-pins.json').read_text())
        require(receipt == {'target': args.target, **pins['targets'][args.target],
                            **pins['portable_delivery']}, 'clean restore differs from WP5 pin')
    (folder/'restore.json').write_text(json.dumps(receipt, indent=2)+'\n')
    print(f'PASS {args.target}: {root}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--blender', default='/opt/homebrew/bin/blender')
    parser.add_argument('--cooker', type=Path, required=True)
    parser.add_argument('--checkpoint', type=Path, required=True)
    parser.add_argument('--target', choices=TARGETS, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--candidate', action='store_true', help='report a candidate without enforcing selected pins')
    restore(parser.parse_args())


if __name__ == '__main__':
    main()
