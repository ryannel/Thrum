"""Run or retain the fixed-view comparisons and the elapsed forest-floor walk."""

import argparse
import gzip
import json
from pathlib import Path
import shutil
import subprocess
import sys
import os

from read_views import entries, require
from inspect_delivery import sha

EXTENT = (1280, 720)
HOURS = {'east': 7.6, 'west': 16.4}


def takes(has_control):
    yield 'trail-hold', 'cutout@trail', 'west', 'fixed'
    yield 'trail-walk', 'cutout@trail', 'west', 'realtime'
    for view in ('below', 'alongside'):
        yield view, f'cutout@{view}', 'west', 'fixed'
        if has_control:
            yield f'{view}-rejected', f'rejected@{view}', 'west', 'fixed'
    for view in ('skyline', 'overlook'):
        for light in HOURS:
            for arm in ('geometry', 'cutout', 'baked'):
                yield f'{view}-{light}-{arm}', f'{arm}@{view}', light, 'fixed'


def write(path, data):
    path.write_text(json.dumps(data, indent=2)+'\n')


def read(path):
    return json.loads(path.read_text())


def run(cmd, **kwargs):
    print(' '.join(map(str, cmd)), flush=True)
    subprocess.run(list(map(str, cmd)), check=True, **kwargs)


def compare(args):
    trial = args.output.resolve()
    trial.mkdir(parents=True, exist_ok=True)
    (trial/'recipes').mkdir(exist_ok=True)
    route = read(Path('examples/v1-game/routes/moving-v1.json'))
    options = trial/'recipes'
    witness = trial/'takes.json'
    witnesses = read(witness) if witness.exists() else {}
    for name, mode, light, clock in takes(args.control_store is not None):
        if args.take and name not in args.take:
            continue
        location = trial/name
        if name in witnesses:
            continue
        require(not location.exists(), f'inspect or remove the incomplete attempt for {name} before rerun')
        store = (args.control_store if mode.startswith('rejected') else args.store).resolve()
        root, _ = entries(store)
        params = {'world.paused': True, 'sky.solar_time': HOURS[light]}
        option = options/f'{name}.params.json'
        write(option, params)
        web_route = options/f'{name}.route.json'
        write(web_route, {**route, 'cooked_root': root, 'overlay': 'off'})
        realtime = clock == 'realtime'
        if args.target == 'mac-metal':
            env = dict(os.environ, THRUM_VEGETATION_PATH=mode, THRUM_VEGETATION_WIND='still')
            command = [sys.executable, 'scripts/capture_v1_runtime.py', '--binary', args.binary,
                       '--case', 'clouds-inspect' if realtime else 'checkpoint', '--mode', clock,
                       '--scene', 'vegetation', '--store', store, '--recipe', 'portable',
                       '--extent', *EXTENT, '--overlay', 'off', '--reconstruction', 'taau',
                       '--params', option, '--output', location, '--defer']
            if realtime:
                motion = options/f'{name}.native-motion.json'
                write(motion, {'kind': 'vegetation_orbit'})
                command += ['--cloud-take', motion, '--admission', 'wait']
        else:
            env = os.environ.copy()
            view = options/f'{name}.web-view.json'
            record = {'extent': EXTENT, 'duration_seconds': 8, 'params': params}
            if realtime:
                record.update(orbit_time=0, motion={'kind': 'vegetation_orbit'})
            write(view, record)
            command = ['node', 'scripts/capture_v1_browser.mjs', '--scene', 'vegetation', '--mode',
                       clock, '--reconstruction', 'taau', '--vegetation-store', store, '--web-root',
                       args.web_root, '--overlay', 'off', '--route-file', web_route, '--cloud-view',
                       view, '--foliage', mode, '--wind', 'still', '--wasm-receipt', 'on',
                       '--output', location]
        run(command, env=env)
        witnesses[name] = {'cooked_root': root, 'target': args.target,
                           'representation': mode, 'solar_hour': HOURS[light], 'clock': clock,
                           'argv': [str(v) for v in command]}
        write(witness, witnesses)


def retain(args):
    """Retain submitted frames, compact bindings and a true elapsed walk per target."""
    module = Path.cwd()/'scripts'
    sys.path.insert(0, str(module))
    from prove_vegetation_stand import to_png, web_movie

    args.evidence.mkdir(parents=True, exist_ok=True)
    witnesses = read(args.output/'takes.json')
    for name, witness in witnesses.items():
        path = args.output/name
        native = witness['target'] == 'mac-metal'
        realtime = witness['clock'] == 'realtime'
        manifest = read(path/'manifest.json')
        if native and manifest.get('packaging_pending'):
            run([sys.executable, 'scripts/capture_v1_runtime.py', '--output', path, '--finalize'])
            manifest = read(path/'manifest.json')
        runtime = read(path/'runtime.json')
        records = manifest['records']
        require(manifest['complete'] and runtime['complete'] and records, f'{name}: incomplete capture')
        veg = runtime['vegetation']
        require(veg['drawn'] == 1 and veg['draw_path'] == 'Some(Direct)' and not veg['errors']
                and veg['cooked_root'] == witness['cooked_root'], f'{name}: wrong submitted forest')
        product = args.binary if native else args.web_root/'v1_game_bg.wasm'
        binary_hash = manifest['binary_sha256' if native else 'instantiated_wasm_sha256']
        require(binary_hash == sha(product), f'{name}: wrong executable')
        if native:
            require(runtime['backend'] == 'Metal', f'{name}: not Mac Metal')
        else:
            # The capture driver independently refuses CPU/WebGPU fallbacks.
            adapter = manifest.get('capability_witness', runtime.get('adapter'))
            require('Apple' in str(adapter) or 'apple' in str(adapter), f'{name}: no hardware WebGPU witness')
        if realtime and native:
            origin = records[0]['submit_ns']
            for label, t in (('start', .7), ('near', 3.9), ('approach', 5.2), ('held', 7.6)):
                record = min(records, key=lambda r: abs(r['submit_ns']-origin-t*1e9))
                shutil.copyfile(path/'png'/f'{record["submission_id"]:06}.png',
                                args.evidence/f'{name}-{label}.png')
            shutil.copyfile(path/'preview-1x.mp4', args.evidence/f'{name}.mp4')
        elif realtime:
            web_movie(args.evidence, name, path, records)
        elif native:
            shutil.copyfile(path/'png'/f"{records[0]['submission_id']:06}.png",
                            args.evidence/f'{name}.png')
        else:
            with gzip.open(path/records[0]['file']) as image:
                to_png(image.read(), args.evidence/f'{name}.png')
        report = {**witness, 'source_revision': manifest['source_revision'],
                  'artifact_sha256': binary_hash, 'runtime': veg, 'frames': len(records),
                  'device': runtime.get('device', runtime.get('adapter')),
                  'products': manifest.get('cooked_hashes', manifest.get('cooked')),
                  'capability_witness': manifest.get('capability_witness'), 'stage': manifest.get('stage')}
        write(args.evidence/f'{name}.json', report)
    shutil.copytree(args.output/'recipes', args.evidence/'recipes', dirs_exist_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('run', 'retain'))
    parser.add_argument('--target', choices=('mac-metal', 'chrome-webgpu'), required=True)
    parser.add_argument('--store', type=Path, required=True)
    parser.add_argument('--control-store', type=Path)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--evidence', type=Path)
    parser.add_argument('--binary', type=Path, default=Path('target/release/v1-game'))
    parser.add_argument('--web-root', type=Path, default=Path('target/v1-game-web-proving'))
    parser.add_argument('--take', action='append')
    args = parser.parse_args()
    (compare if args.action == 'run' else retain)(args)


if __name__ == '__main__':
    main()
