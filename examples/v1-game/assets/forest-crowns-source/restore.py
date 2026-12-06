"""Restore a walking crown delivery into a fresh staging directory and cook it."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess

from inspect_delivery import HERE, TARGETS, audit, require

CHECKPOINT = 'd8f9af0579a84bd9ba93adde5a05113db8722dbb'
BASE_ASSETS = 'examples/v1-game/assets/vegetation'


def cook_delivery(folder, generated, checkpoint, cooker):
    """Combine the editable delivery with the unchanged contextual products."""
    source = folder/'source'
    for kind in ('meshes', 'textures'):
        base = checkpoint/BASE_ASSETS/kind
        for path in sorted(base.iterdir()):
            comparison = subprocess.run(
                ['git', '-C', checkpoint, 'show', f'{CHECKPOINT}:{BASE_ASSETS}/{kind}/{path.name}'],
                capture_output=True, check=True).stdout
            require(comparison == path.read_bytes(), f'different checkpoint input {path.name}')
        shutil.copytree(base, source/kind)
        for path in sorted((generated/kind).iterdir()):
            staged = source/kind/path.name
            require(not staged.exists(), f'crown restoration would overwrite {staged.name}')
            shutil.copyfile(path, staged)

    store = folder/'store'
    subprocess.run([cooker.resolve(), 'cook', source, store], check=True)
    return store


def restore(args):
    folder = args.output.resolve()
    folder.mkdir()
    generated = folder/'delivery'
    subprocess.run([args.blender, '--background', '--factory-startup', '--threads', '1',
                    '--python-exit-code', '1', '--python', HERE/'bake.py', '--', generated],
                   check=True)
    store = cook_delivery(folder, generated, args.checkpoint, args.cooker)
    receipt = audit(store, generated, args.target)
    serialized = json.dumps(receipt, indent=2)+'\n'
    pins = HERE/'walking-crown-pins.json'
    if not args.candidate:
        reference = json.loads(pins.read_text())
        require(json.loads(serialized) == {'target': args.target, **reference['targets'][args.target],
                                           **reference['portable_delivery']},
                'clean restore differs from selected pin')
    (folder/'restore.json').write_text(serialized)
    print(f'PASS {args.target}: {receipt["audition_generation_1"]}')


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
