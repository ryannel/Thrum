#!/usr/bin/env python3
"""Record the fixed and elapsed T2 stand and the matched, capture-off cost arms.

Use prebuilt binaries and a fresh cooked store. Wrap only a target's 'run' in
the orchestrate gpu or chrome lock, then pack the final effect-free record.
"""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import time

from check_canopy_cost import PIN, pinned_publications
from run_v1_showcase import store_root

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / 'examples/v1-game/assets/vegetation'
VIEWPORT = [1280, 720]
SOLAR_HOURS = 17.28
ARMS = ('geometry', 'cutout', 'off')
TARGETS = ('mac-metal', 'chrome-webgpu')
VISUAL_TAKES = ('fixed-still', 'fixed-crosswind', 'walk-still', 'walk-crosswind')
MEASUREMENT_TAKES = ('cover-geometry', 'cover-cutout', 'cost-off', 'cost-cutout', 'cost-geometry')


def write(path, value):
    path.write_text(json.dumps(value, separators=(',', ':'), allow_nan=False) + '\n')


def read(path):
    return json.loads(path.read_text())


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def capture_identity(path, target, identity, manifest, runtime):
    binary_key = 'binary_sha256' if target == 'mac-metal' else 'instantiated_wasm_sha256'
    if (manifest['source_revision'] != identity['revision']
            or manifest[binary_key] != identity['binary_sha256']):
        raise ValueError(f'{path}: capture revision or executable does not match the recorded run')
    vegetation = runtime['vegetation']
    if (vegetation['cooked_root'] != identity['cooked_root'] or vegetation['drawn'] != 1
            or vegetation['errors'] or vegetation['draw_path'] != 'Some(Direct)'):
        raise ValueError(f'{path}: cooked stand did not settle on the matched portable direct path')
    return vegetation


def capture_wind(target, manifest, runtime):
    if target == 'mac-metal':
        return manifest['environment']['THRUM_VEGETATION_WIND']
    return runtime['wind']


def run(args):
    import os
    target = args.output / args.target
    target.mkdir(parents=True, exist_ok=True)
    view = {'extent': VIEWPORT, 'duration_seconds': 8, 'params': {'sky.solar_time': SOLAR_HOURS}}
    params = target / 'params.json'
    write(params, {'world.paused': True, 'sky.solar_time': SOLAR_HOURS})
    root = store_root(args.store)
    if root != pinned_publications()[args.target]:
        raise ValueError(f'{args.target}: the store is not the accepted WP5 walking publication')
    route = read(ROOT / 'examples/v1-game/routes/moving-v1.json')
    route['cooked_root'] = root
    route['overlay'] = 'off'
    route_path = target / 'attach.json'
    write(route_path, route)
    takes = {
        'fixed-still': ('cutout', 'still', 'fixed'),
        'fixed-crosswind': ('cutout', 'crosswind', 'fixed'),
        'walk-still': ('cutout', 'still', 'realtime'),
        'walk-crosswind': ('cutout', 'crosswind', 'realtime'),
        'cover-geometry': ('geometry-coverage', 'still', 'observer'),
        'cover-cutout': ('cutout-coverage', 'still', 'observer'),
        'cost-off': ('off', 'still', 'observer'),
        'cost-geometry': ('geometry', 'still', 'observer'),
        'cost-cutout': ('cutout', 'still', 'observer'),
    }
    names = args.take or list(takes)
    for name in names:
        arm, wind, mode = takes[name]
        output = target / name
        if output.exists():
            manifest = read(output / 'manifest.json')
            if (manifest['complete'] or manifest.get('capture_complete')
                    or (mode == 'observer' and manifest.get('observer_only')
                        and not manifest.get('failure') and read(output / 'runtime.json')['complete'])):
                continue
            raise ValueError(f'{output} exists but did not complete')
        observer = mode == 'observer'
        walk = name.startswith('walk-')
        prefix = os.environ.copy()
        if args.target == 'mac-metal':
            take = target / 'take.json'
            write(take, {'kind': 'vegetation_orbit' if walk else 'vegetation_hold'})
            prefix.update(THRUM_VEGETATION_PATH=arm, THRUM_VEGETATION_WIND=wind,
                          THRUM_CAPTURE_PASS_TIMINGS='on')
            cmd = [
                sys.executable, 'scripts/capture_v1_runtime.py',
                '--binary', str(args.binary), '--store', str(args.store), '--scene', 'vegetation',
                '--output', str(output), '--extent', *map(str, VIEWPORT),
                '--recipe', 'portable', '--params', str(params), '--reconstruction', 'taau',
                '--mode', 'realtime' if observer else mode,
            ]
            if mode != 'fixed':
                cmd.extend(['--case', 'clouds-inspect', '--cloud-take', str(take), '--admission', 'wait'])
            else:
                cmd.extend(['--case', 'checkpoint'])
            if observer:
                cmd.append('--observer-only')
            else:
                cmd.append('--defer')
        else:
            view_path = target / 'view.json'
            write(view_path, view | ({'motion': {'kind': 'vegetation_orbit'}, 'orbit_time': 0} if walk else {}))
            cmd = [
                'node', 'scripts/capture_v1_browser.mjs', '--scene', 'vegetation',
                '--vegetation-store', str(args.store), '--web-root', str(args.web_root),
                '--route-file', str(route_path), '--cloud-view', str(view_path),
                '--mode', 'realtime' if observer else mode, '--reconstruction', 'taau',
                '--foliage', arm, '--wind', wind, '--output', str(output),
                '--control', 'off' if observer else 'ordinary', '--wasm-receipt', 'on',
            ]
        print(' '.join(cmd), flush=True)
        subprocess.run(cmd, check=True, env=prefix)
    if args.target == 'mac-metal':
        product = args.binary
    else:
        product = args.web_root / 'v1_game_bg.wasm'
    write(target / 'identity.json', {
        'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
        'cooked_root': root, 'binary_sha256': sha(product),
    })


def to_png(raw, output):
    subprocess.run(['ffmpeg', '-v', 'error', '-f', 'rawvideo', '-pixel_format', 'rgba',
                    '-video_size', 'x'.join(map(str, VIEWPORT)), '-i', 'pipe:0',
                    '-frames:v', '1', '-threads', '1', str(output)], input=raw, check=True)


def landmarks(records, key, units_per_second):
    """Choose matching elapsed samples even when the targets submit at different rates."""
    origin = records[0][key]
    return {
        label: min(range(len(records)), key=lambda i: abs(records[i][key] - origin - t * units_per_second))
        for label, t in (('start', 0), ('backlight', 3.9), ('floor', 6.7), ('held', 7.6))
    }


def retain(args):
    evidence = args.evidence
    targets = ('mac-metal', 'chrome-webgpu')
    identities = {target: read(args.output / target / 'identity.json') for target in targets}
    if len({identity['revision'] for identity in identities.values()}) != 1:
        raise ValueError('visual proof targets disagree on the revision')
    pins = pinned_publications()
    if any(identity['cooked_root'] != pins[target] for target, identity in identities.items()):
        raise ValueError('visual proof did not use each target’s accepted walking publication')
    evidence.mkdir(parents=True, exist_ok=True)
    for target, identity in identities.items():
        target_output = args.output / target
        folder = evidence / target
        folder.mkdir(exist_ok=True)
        for name in VISUAL_TAKES:
            source = target_output / name
            manifest = read(source / 'manifest.json')
            if target == 'mac-metal' and manifest.get('packaging_pending'):
                subprocess.run([sys.executable, 'scripts/capture_v1_runtime.py', '--output',
                                str(source), '--finalize'], check=True)
                manifest = read(source / 'manifest.json')
            runtime = read(source / 'runtime.json')
            if not manifest['complete'] or not runtime['complete'] or not manifest['records']:
                raise ValueError(f'{source}: incomplete target run')
            vegetation = capture_identity(source, target, identity, manifest, runtime)
            wind = capture_wind(target, manifest, runtime)
            if wind != name.split('-', 1)[1]:
                raise ValueError(f'{source}: capture wind does not match the take')
            records = manifest['records']
            if target == 'mac-metal':
                if name.startswith('fixed'):
                    shutil.copyfile(source / 'png' / f"{records[0]['submission_id']:06}.png",
                                    folder / f'{name}.png')
                else:
                    shutil.copyfile(source / 'preview-1x.mp4', folder / f'{name}.mp4')
                    for label, index in landmarks(records, 'submit_ns', 1e9).items():
                        frame = source / 'png' / f"{records[index]['submission_id']:06}.png"
                        shutil.copyfile(frame, folder / f'{name}-{label}.png')
            else:
                if name.startswith('fixed'):
                    with gzip.open(source / records[0]['file']) as image:
                        to_png(image.read(), folder / f'{name}.png')
                else:
                    web_movie(folder, name, source, records)
            write(folder / f'{name}-receipt.json', {
                'source_revision': identity['revision'], 'binary_sha256': identity['binary_sha256'],
                'cooked_root': identity['cooked_root'], 'target': target,
                'mode': manifest.get('mode', runtime.get('mode')),
                'wind': wind,
                'adapter': ({'vendor': runtime['adapter'], 'backend': runtime['backend']}
                            if target == 'mac-metal' else manifest['gpu']), 'records': records,
                'complete': manifest['complete'], 'diagnostics': vegetation,
                'cooked': manifest.get('cooked', runtime.get('vegetation', {}).get('cooked_root')),
                'timing': runtime.get('scheduling', runtime.get('presentation_lead_policy')),
            })


def web_movie(folder, name, source, records):
    frames = source / 'movie-frames'
    frames.mkdir(exist_ok=True)
    if not all((frames / f'{i:05}.png').exists() for i in range(len(records))):
        # Decode the verified original stream without starting a process for each frame.
        with subprocess.Popen(['ffmpeg', '-y', '-v', 'error', '-f', 'rawvideo', '-pixel_format', 'rgba',
                               '-video_size', 'x'.join(map(str, VIEWPORT)), '-i', 'pipe:0', '-threads', '2',
                               '-start_number', '0', str(frames / '%05d.png')], stdin=subprocess.PIPE) as encoder:
            for record in records:
                with gzip.open(source / record['file']) as image:
                    shutil.copyfileobj(image, encoder.stdin)
            encoder.stdin.close()
            if encoder.wait():
                raise ValueError(f'{source}: could not decode the original frames')
    concat = ['ffconcat version 1.0']
    for i, record in enumerate(records):
        concat.append(f"file 'movie-frames/{i:05}.png'")
        seconds = (records[i + 1]['submit_ms'] - record['submit_ms']) / 1000 if i+1 < len(records) else 1/60
        concat.append(f'duration {seconds:.9f}')
    for label, index in landmarks(records, 'submit_ms', 1e3).items():
        shutil.copyfile(frames / f'{index:05}.png', folder / f'{name}-{label}.png')
    concat.append(concat[-2])
    (source / 'movie.ffconcat').write_text('\n'.join(concat) + '\n')
    subprocess.run(['ffmpeg', '-y', '-v', 'error', '-f', 'concat', '-i', 'movie.ffconcat',
                    '-vf', 'fps=60', '-c:v', 'libx264', '-threads', '4', '-crf', '18', '-pix_fmt', 'yuv420p',
                    str((folder / f'{name}.mp4').resolve())], cwd=source, check=True)


def timing(path, target, identity):
    manifest, runtime = read(path / 'manifest.json'), read(path / 'runtime.json')
    if (not manifest.get('observer_only') or manifest.get('failure') or not runtime['complete']
            or manifest['records']):
        raise ValueError(f'{path}: incomplete capture-off receipt')
    vegetation = capture_identity(path, target, identity, manifest, runtime)
    if capture_wind(target, manifest, runtime) != 'still':
        raise ValueError(f'{path}: timing arm did not hold still air')
    if target == 'mac-metal':
        samples = [{'submission': s['submission_id'], 'frame_ns': s['timed_pass_span_ns'],
                    'passes_ns': dict(s['gpu_pass_ns'])}
                   for s in runtime['gpu'] if s['timed_pass_span_ns'] and s['gpu_pass_ns']]
        load = manifest['system_load']
        load_1m = [load[f'{key}_load_1_5_15'][0] for key in ('before', 'after')]
        adapter = {'vendor': runtime['adapter'], 'backend': runtime['backend']}
        extent = runtime['extent']
    else:
        samples = [{'submission': s['submission'], 'frame_ns': s['frame_gpu_ns'],
                    'passes_ns': s['pass_gpu_ns']} for s in runtime['cost']['frames']
                   if s['frame_gpu_ns']]
        load_1m = [manifest[f'load_{key}'][0] for key in ('before', 'after')]
        adapter = {'devices': manifest['gpu']['gpu']['devices'],
                   'renderer': manifest['gpu']['gpu']['auxAttributes']['glRenderer']}
        extent = runtime['cloud_view']['extent']
    return {
        'samples': samples[-120:], 'capture_enabled': not manifest['observer_only'],
        'viewport': extent, 'cooked_root': vegetation['cooked_root'],
        'source_revision': identity['revision'], 'binary_sha256': identity['binary_sha256'],
        'plantings_blake3': vegetation['plantings_blake3'],
        'crown_representation': vegetation['crown_representation'],
        'adapter': adapter, 'load_1m': load_1m, 'draws': vegetation['draws'],
        'coverage': vegetation['coverage'], 'camera': vegetation['camera'],
    }


def pack(args):
    combined_reservation = args.output / 'reservation.json'
    if combined_reservation.exists():
        reservation_fields = {'reservation': read(combined_reservation)}
    else:
        reservation_fields = {
            'reservations': {target: read(args.output / target / 'reservation.json') for target in TARGETS},
        }
    record = {
        'wind': 'still', 'solar_hours': SOLAR_HOURS, 'viewport': VIEWPORT,
        **reservation_fields, 'delivery_pin_sha256': sha(ROOT / PIN),
        'plantings_sha256': sha(ASSETS / 'plantings.json'), 'targets': {},
        'attribution': 'Matched enabled and disabled medians in the shared opaque and Sun map passes. '
        'A separate raster replay counts pre-depth candidates, surviving alpha samples and unique affected pixels. '
        'The ratio of sample counts to unique surviving pixels is a projected overdraw proxy, not a hardware invocation counter.',
    }
    for target in TARGETS:
        folder = args.output / target
        identity = read(folder / 'identity.json')
        if record.setdefault('revision', identity['revision']) != identity['revision']:
            raise ValueError(f'{target} does not match the first revision stamp')
        arms = {name: timing(folder / f'cost-{name}', target, identity) for name in ARMS}
        for name in ARMS[:2]:
            probe = timing(folder / f'cover-{name}', target, identity)
            if (probe['crown_representation'] != arms[name]['crown_representation']
                    or probe['plantings_blake3'] != arms[name]['plantings_blake3']
                    or probe['camera'] != arms[name]['camera'] or probe['viewport'] != arms[name]['viewport']
                    or probe['cooked_root'] != arms[name]['cooked_root'] or probe['draws'] != arms[name]['draws']):
                raise ValueError(f'{target}/{name} raster replay changed the workload')
            arms[name]['coverage'] = probe['coverage']
        camera = arms['cutout']['camera']
        if any(arm['camera'] != camera for arm in arms.values()):
            raise ValueError(f'{target} camera changed between arms')
        if any(abs(a-b) > 1e-5 for key in camera
               for a, b in zip(camera[key], record.setdefault('camera', camera)[key])):
            raise ValueError('native and browser cameras differ')
        for arm in arms.values():
            if record.setdefault('plantings_blake3', arm['plantings_blake3']) != arm['plantings_blake3']:
                raise ValueError(f'{target} rendered a different compiled planting list')
        receipts = {}
        for take in VISUAL_TAKES:
            path = args.evidence / target / f'{take}-receipt.json'
            receipts[take] = sha(path)
        record['targets'][target] = {
            'takes': receipts, 'selected': 'cutout', 'path': 'portable-indexed-instancing', 'arms': arms,
            'adapter': arms['cutout']['adapter'], 'binary_sha256': identity['binary_sha256'],
            'cooked_root': identity['cooked_root'],
        }
    args.evidence.mkdir(exist_ok=True, parents=True)
    write(args.evidence / 'stand.json', record)


def measure(args):
    # The orchestrate foreground lock owns this claim and clears it on exit.
    claim = Path(subprocess.check_output(
        ['git', 'rev-parse', '--git-common-dir'], text=True).strip()) / 'orchestrate/quiet.json'
    reservation = read(claim)
    if reservation['work_package'] != 'VEGETATION WP1' or not reservation['lease']:
        raise ValueError('run measure in the WP1 foreground quiet window')
    began = time.time()
    takes = list(args.take or MEASUREMENT_TAKES)
    if args.target:
        stores = {args.target: args.store}
    else:
        stores = {'mac-metal': args.mac_store, 'chrome-webgpu': args.chrome_store}
    for target, store in stores.items():
        args.target = target
        args.store = store
        args.take = takes
        folder = args.output / target
        if any((folder / take).exists() for take in takes):
            raise ValueError('quiet measurement needs fresh output for every arm')
        run(args)
    if read(claim)['id'] != reservation['id']:
        raise ValueError('the quiet claim changed during the stand run')
    if len(stores) == 1:
        target = next(iter(stores))
        write(args.output / target / 'reservation.json', {
            'claim': reservation, 'started_unix': began, 'finished_unix': time.time(),
            'target': target, 'takes': takes,
        })
    else:
        write(args.output / 'reservation.json', {
            'claim': reservation, 'started_unix': began, 'finished_unix': time.time(),
            'targets': list(TARGETS), 'takes': takes,
        })


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['run', 'retain', 'measure', 'pack'])
    parser.add_argument('--target', choices=['mac-metal', 'chrome-webgpu'])
    parser.add_argument('--take', action='append')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--store', type=Path)
    parser.add_argument('--mac-store', type=Path)
    parser.add_argument('--chrome-store', type=Path)
    parser.add_argument('--web-root', type=Path, default=Path('target/vegetation-web'))
    parser.add_argument('--binary', type=Path, default=Path('target/debug/v1-game'))
    parser.add_argument('--evidence', type=Path, default=Path('.orchestrate/evidence/VEGETATION/WP1'))
    opts = parser.parse_args()
    if opts.action == 'run' and not (opts.target and opts.store):
        parser.error('run requires --target and --store')
    if opts.action == 'measure' and not ((opts.target and opts.store) or (opts.mac_store and opts.chrome_store)):
        parser.error('measure requires --target and --store, or --mac-store and --chrome-store')
    {'run': run, 'retain': retain, 'measure': measure, 'pack': pack}[opts.action](opts)
