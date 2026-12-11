"""Capture the ground-kit audition patch on one target: held views and the walk, morning and grazing light.

python3 examples/v1-game/assets/forest-ground-kit-source/capture.py --target mac-metal \
    --store <restored store> --output <run folder> --evidence <folder> [--take NAME ...]

Run from the repository root under `lock gpu` (Mac) or `lock chrome` (Chrome). Each take is captured with
`scripts/capture_v1_runtime.py` or `scripts/capture_v1_browser.mjs`, then the reviewed image or movie and
a receipt (revision, binary, cooked root, adapter, light, wind) are copied to `--evidence/<target>/`.
"""

import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT/'scripts'))
from prove_vegetation_ridge import _extract_web_movie, to_png  # noqa: E402
from run_v1_showcase import store_root  # noqa: E402

VIEWPORT = [1280, 720]
LIGHTS = {'morning': 7.36, 'grazing': 17.3}
VIEWS = ('down', 'along', 'transition', 'face', 'slab', 'overview')
WALK_SECONDS = 13
TAKES = {f'{view}-{light}': (view, light) for view in VIEWS for light in LIGHTS}
TAKES |= {f'walk-{light}': ('walk', light) for light in LIGHTS}


def write(path, data):
    path.write_text(json.dumps(data, indent=1)+'\n')


def read(path):
    return json.loads(path.read_text())


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def capture(args, name, root, route_path):
    view, light = TAKES[name]
    walk = view == 'walk'
    wind = 'crosswind' if walk else 'still'
    mode = 'realtime' if walk else 'fixed'
    folder = args.output/args.target
    output = folder/name
    if output.exists():
        shutil.rmtree(output)
    env = os.environ.copy()
    if args.target == 'mac-metal':
        params = folder/f'params-{name}.json'
        write(params, {'world.paused': True, 'sky.solar_time': LIGHTS[light]})
        env.update(THRUM_VEGETATION_PATH=f'ground-kit-{view}', THRUM_VEGETATION_WIND=wind)
        cmd = [sys.executable, 'scripts/capture_v1_runtime.py', '--binary', args.binary, '--store', args.store,
               '--scene', 'vegetation', '--output', output, '--extent', *VIEWPORT, '--recipe', 'portable',
               '--params', params, '--reconstruction', 'taau', '--mode', mode]
        if walk:
            take = folder/f'take-{name}.json'
            write(take, {'kind': 'vegetation_ground_walk'})
            cmd += ['--case', 'clouds-inspect', '--cloud-take', take, '--admission', 'wait']
        else:
            cmd += ['--case', 'checkpoint']
    else:
        spec = folder/f'view-{name}.json'
        data = {'extent': VIEWPORT, 'duration_seconds': WALK_SECONDS if walk else 8,
                'params': {'sky.solar_time': LIGHTS[light]}}
        if walk:
            data |= {'motion': {'kind': 'vegetation_ground_walk'}, 'ground_walk_time': 0}
        write(spec, data)
        cmd = ['node', 'scripts/capture_v1_browser.mjs', '--scene', 'vegetation', '--vegetation-store', args.store,
               '--web-root', args.web_root, '--route-file', route_path, '--cloud-view', spec, '--mode', mode,
               '--reconstruction', 'taau', '--foliage', f'ground-kit-{view}', '--wind', wind, '--output', output,
               '--control', 'ordinary', '--wasm-receipt', 'on']
    print('RUN', name, flush=True)
    subprocess.run([str(x) for x in cmd], check=True, env=env, cwd=ROOT)
    retain(args, name, root, mode, wind, light)


def retain(args, name, root, mode, wind, light):
    source = args.output/args.target/name
    folder = args.evidence/args.target
    folder.mkdir(parents=True, exist_ok=True)
    manifest = read(source/'manifest.json')
    records = manifest['records']
    if args.target == 'mac-metal':
        runtime = read(source/'runtime.json')
        adapter = {'vendor': runtime['adapter'], 'backend': runtime['backend']}
        frames = [source/'png'/f"{r['submission_id']:06}.png" for r in records]
        if mode == 'fixed':
            shutil.copyfile(frames[-1], folder/f'{name}.png')
        else:
            shutil.copyfile(source/'preview-1x.mp4', folder/f'{name}.mp4')
            for label, frac in (('start', .05), ('mid', .5), ('end', .92)):
                shutil.copyfile(frames[min(len(frames)-1, int(frac*len(frames)))], folder/f'{name}-{label}.png')
    else:
        adapter = manifest['gpu']
        if mode == 'fixed':
            with gzip.open(source/records[-1]['file']) as image:
                to_png(image.read(), folder/f'{name}.png')
        else:
            _extract_web_movie(folder, name, source, records)
    product = args.binary if args.target == 'mac-metal' else args.web_root/'v1_game_bg.wasm'
    write(folder/f'{name}-receipt.json', {
        'source_revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True, cwd=ROOT).strip(),
        'binary_sha256': sha(product), 'cooked_root': root, 'target': args.target, 'mode': mode,
        'wind': wind, 'light': light, 'solar_time': LIGHTS[light], 'adapter': adapter,
        'frames': len(records),
    })


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target', choices=('mac-metal', 'chrome-webgpu'), required=True)
    parser.add_argument('--store', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/v1-game')
    parser.add_argument('--web-root', type=Path, default=ROOT/'target/v1-game-web-proving')
    parser.add_argument('--take', action='append', choices=sorted(TAKES))
    args = parser.parse_args()
    args.store, args.output, args.evidence = (p.resolve() for p in (args.store, args.output, args.evidence))
    (args.output/args.target).mkdir(parents=True, exist_ok=True)
    root = store_root(args.store)
    route = read(ROOT/'examples/v1-game/routes/moving-v1.json')
    route |= {'cooked_root': root, 'overlay': 'off'}
    route_path = args.output/args.target/'attach.json'
    write(route_path, route)
    for name in args.take or TAKES:
        capture(args, name, root, route_path)


if __name__ == '__main__':
    main()
