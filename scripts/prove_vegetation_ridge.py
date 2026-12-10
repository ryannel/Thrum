#!/usr/bin/env python3
"""Record WP2 bank-to-ridge visuals, overlook edits, basin mirror comparison, WP2.6 audits
and paired WP2.7 capture-off workload timings on Mac Metal and hardware Chrome WebGPU."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

from check_canopy_cost import (
    RIDGE_WORKLOADS,
    TARGETS,
    pinned_family_publications,
    validate_ridge,
)
from run_v1_showcase import store_root

ROOT = Path(__file__).resolve().parents[1]
VIEWPORT = [1280, 720]
SUNSET_HOURS = 17.9
MORNING_HOURS = 7.36

# Visual takes: (arm, wind, mode, solar_hours, motion_kind)
VISUAL_TAKES = {
    'ridge-walk': ('ridge', 'crosswind', 'realtime', SUNSET_HOURS, 'vegetation_ridge_walk'),
    'inside-stand-fixed': ('inside-stand', 'crosswind', 'fixed', SUNSET_HOURS, None),
    'crossover-fixed': ('crossover', 'crosswind', 'fixed', SUNSET_HOURS, None),
    'grazing-ridge-fixed': ('grazing-ridge', 'crosswind', 'fixed', SUNSET_HOURS, None),
    'overlook-edit': ('overlook', 'east', 'realtime', SUNSET_HOURS, 'vegetation_overlook_edit'),
    'overlook-sunset-east': ('overlook', 'east', 'fixed', SUNSET_HOURS, None),
    'overlook-sunset-west': ('overlook', 'west', 'fixed', SUNSET_HOURS, None),
    'overlook-morning-west': ('overlook', 'west', 'fixed', MORNING_HOURS, None),
    'basin-fixed': ('basin', 'crosswind', 'fixed', SUNSET_HOURS, None),
    'basin-mirror-eye': ('basin-mirror-eye', 'crosswind', 'fixed', SUNSET_HOURS, None),
}

# WP2.6 equal projected size geometry vs impostor audit takes (side + above, Sun reversed)
AUDIT_TAKES = {
    'audit-full-east': ('audit-full', 'still', 'fixed', MORNING_HOURS, None),
    'audit-impostor-east': ('audit-impostor', 'still', 'fixed', MORNING_HOURS, None),
    'audit-full-west': ('audit-full', 'still', 'fixed', SUNSET_HOURS, None),
    'audit-impostor-west': ('audit-impostor', 'still', 'fixed', SUNSET_HOURS, None),
    'audit-full-above': ('audit-full-above', 'still', 'fixed', SUNSET_HOURS, None),
    'audit-impostor-above': ('audit-impostor-above', 'still', 'fixed', SUNSET_HOURS, None),
}

# WP2.7 paired capture-off timing + coverage takes
COST_TAKES = {
    'cost-inside-stand-enabled': ('inside-stand', 'still', 'observer', SUNSET_HOURS, None),
    'cost-inside-stand-off': ('inside-stand-off', 'still', 'observer', SUNSET_HOURS, None),
    'cover-inside-stand': ('inside-stand-coverage', 'still', 'observer', SUNSET_HOURS, None),
    'cost-crossover-enabled': ('crossover', 'still', 'observer', SUNSET_HOURS, None),
    'cost-crossover-off': ('crossover-off', 'still', 'observer', SUNSET_HOURS, None),
    'cover-crossover': ('crossover-coverage', 'still', 'observer', SUNSET_HOURS, None),
    'cost-grazing-ridge-enabled': ('grazing-ridge', 'still', 'observer', SUNSET_HOURS, None),
    'cost-grazing-ridge-off': ('grazing-ridge-off', 'still', 'observer', SUNSET_HOURS, None),
    'cover-grazing-ridge': ('grazing-ridge-coverage', 'still', 'observer', SUNSET_HOURS, None),
    'cost-reflected-basin-enabled': ('basin', 'still', 'observer', SUNSET_HOURS, None),
    'cost-reflected-basin-off': ('basin-off', 'still', 'observer', SUNSET_HOURS, None),
    'cover-reflected-basin': ('basin-coverage', 'still', 'observer', SUNSET_HOURS, None),
}

ALL_TAKES = VISUAL_TAKES | AUDIT_TAKES | COST_TAKES


def write(path, value):
    path.write_text(json.dumps(value, separators=(',', ':'), allow_nan=False) + '\n')


def read(path):
    return json.loads(path.read_text())


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def to_png(raw, output):
    subprocess.run(
        ['ffmpeg', '-y', '-v', 'error', '-f', 'rawvideo', '-pixel_format', 'rgba',
         '-video_size', 'x'.join(map(str, VIEWPORT)), '-i', 'pipe:0',
         '-frames:v', '1', '-threads', '1', str(output)],
        input=raw,
        check=True,
    )


def run(args):
    target_dir = args.output / args.target
    target_dir.mkdir(parents=True, exist_ok=True)
    root = store_root(args.store)
    expected_root = pinned_family_publications()[args.target]
    if root != expected_root:
        raise ValueError(f'{args.target}: store root {root} != pinned WP2 family {expected_root}')

    route = read(ROOT / 'examples/v1-game/routes/moving-v1.json')
    route['cooked_root'] = root
    route['overlay'] = 'off'
    route_path = target_dir / 'attach.json'
    write(route_path, route)

    if args.take:
        names = args.take
    elif args.group == 'visual':
        names = list(VISUAL_TAKES)
    elif args.group == 'audit':
        names = list(AUDIT_TAKES)
    elif args.group == 'cost':
        names = list(COST_TAKES)
    else:
        names = list(ALL_TAKES)

    for name in names:
        arm, wind, mode, solar_hours, motion_kind = ALL_TAKES[name]
        output = target_dir / name
        if output.exists() and (output / 'manifest.json').exists():
            manifest = read(output / 'manifest.json')
            if (manifest.get('complete') or manifest.get('capture_complete')
                    or (mode == 'observer' and manifest.get('observer_only')
                        and not manifest.get('failure')
                        and (output / 'runtime.json').exists()
                        and read(output / 'runtime.json').get('complete'))):
                print(f'SKIP {args.target}/{name} (already complete)', flush=True)
                continue
            shutil.rmtree(output)

        observer = mode == 'observer'
        prefix = os.environ.copy()
        params_path = target_dir / f'params-{name}.json'
        write(params_path, {'world.paused': True, 'sky.solar_time': solar_hours})

        if args.target == 'mac-metal':
            take_path = target_dir / f'take-{name}.json'
            take_kind = motion_kind or 'vegetation_hold'
            write(take_path, {'kind': take_kind})
            prefix.update(
                THRUM_VEGETATION_PATH=arm,
                THRUM_VEGETATION_WIND=wind,
                THRUM_CAPTURE_PASS_TIMINGS='on',
            )
            cmd = [
                sys.executable, 'scripts/capture_v1_runtime.py',
                '--binary', str(args.binary), '--store', str(args.store),
                '--scene', 'vegetation', '--output', str(output),
                '--extent', *map(str, VIEWPORT), '--recipe', 'portable',
                '--params', str(params_path), '--reconstruction', 'taau',
                '--mode', 'realtime' if observer else mode,
            ]
            if mode != 'fixed':
                cmd.extend(['--case', 'clouds-inspect', '--cloud-take', str(take_path), '--admission', 'wait'])
            else:
                cmd.extend(['--case', 'checkpoint'])
            if observer:
                cmd.append('--observer-only')
            else:
                cmd.append('--defer')
        else:
            view_path = target_dir / f'view-{name}.json'
            view = {'extent': VIEWPORT, 'duration_seconds': 20 if motion_kind == 'vegetation_ridge_walk' else 8, 'params': {'sky.solar_time': solar_hours}}
            if motion_kind == 'vegetation_ridge_walk':
                view['motion'] = {'kind': 'vegetation_ridge_walk'}
                view['ridge_walk_time'] = 0
            elif motion_kind == 'vegetation_overlook_edit':
                view['motion'] = {'kind': 'vegetation_overlook_edit'}
            write(view_path, view)
            cmd = [
                'node', 'scripts/capture_v1_browser.mjs', '--scene', 'vegetation',
                '--vegetation-store', str(args.store), '--web-root', str(args.web_root),
                '--route-file', str(route_path), '--cloud-view', str(view_path),
                '--mode', 'realtime' if observer else mode, '--reconstruction', 'taau',
                '--foliage', arm, '--wind', wind, '--output', str(output),
                '--control', 'off' if observer else 'ordinary', '--wasm-receipt', 'on',
            ]
        print('RUN:', ' '.join(cmd), flush=True)
        subprocess.run(cmd, check=True, env=prefix)

    product = args.binary if args.target == 'mac-metal' else args.web_root / 'v1_game_bg.wasm'
    write(target_dir / 'identity.json', {
        'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
        'cooked_root': root,
        'binary_sha256': sha(product),
    })


def _extract_web_movie(folder, name, source, records):
    frames = source / 'movie-frames'
    frames.mkdir(exist_ok=True)
    if not all((frames / f'{i:05}.png').exists() for i in range(len(records))):
        with subprocess.Popen(
            ['ffmpeg', '-y', '-v', 'error', '-f', 'rawvideo', '-pixel_format', 'rgba',
             '-video_size', 'x'.join(map(str, VIEWPORT)), '-i', 'pipe:0', '-threads', '2',
             '-start_number', '0', str(frames / '%05d.png')],
            stdin=subprocess.PIPE,
        ) as encoder:
            for record in records:
                with gzip.open(source / record['file']) as image:
                    shutil.copyfileobj(image, encoder.stdin)
            encoder.stdin.close()
            if encoder.wait():
                raise ValueError(f'{source}: failed to decode web movie frames')
    concat = ['ffconcat version 1.0']
    for i, record in enumerate(records):
        concat.append(f"file 'movie-frames/{i:05}.png'")
        sec = (records[i + 1]['submit_ms'] - record['submit_ms']) / 1000 if i + 1 < len(records) else 1 / 60
        concat.append(f'duration {max(sec, 0.001):.9f}')
    concat.append(concat[-2])
    (source / 'movie.ffconcat').write_text('\n'.join(concat) + '\n')
    subprocess.run(
        ['ffmpeg', '-y', '-v', 'error', '-f', 'concat', '-i', 'movie.ffconcat',
         '-vf', 'fps=60', '-c:v', 'libx264', '-threads', '4', '-crf', '18', '-pix_fmt', 'yuv420p',
         str((folder / f'{name}.mp4').resolve())],
        cwd=source,
        check=True,
    )
    for label, frac in (('start', 0.05), ('mid', 0.5), ('end', 0.92)):
        idx = min(len(records) - 1, int(frac * len(records)))
        shutil.copyfile(frames / f'{idx:05}.png', folder / f'{name}-{label}.png')


def retain(args):
    evidence = args.evidence
    evidence.mkdir(parents=True, exist_ok=True)
    for target in args.targets:
        target_dir = args.output / target
        identity = read(target_dir / 'identity.json')
        folder = evidence / target
        folder.mkdir(parents=True, exist_ok=True)
        for name, (_, wind, mode, _, _) in (VISUAL_TAKES | AUDIT_TAKES).items():
            source = target_dir / name
            if not source.exists():
                continue
            manifest = read(source / 'manifest.json')
            if target == 'mac-metal' and manifest.get('packaging_pending'):
                subprocess.run(
                    [sys.executable, 'scripts/capture_v1_runtime.py', '--output', str(source), '--finalize'],
                    check=True,
                )
                manifest = read(source / 'manifest.json')
            runtime = read(source / 'runtime.json')
            records = manifest['records']
            if target == 'mac-metal':
                if mode == 'fixed':
                    shutil.copyfile(
                        source / 'png' / f"{records[0]['submission_id']:06}.png",
                        folder / f'{name}.png',
                    )
                else:
                    shutil.copyfile(source / 'preview-1x.mp4', folder / f'{name}.mp4')
                    for label, frac in (('start', 0.05), ('mid', 0.5), ('end', 0.92)):
                        idx = min(len(records) - 1, int(frac * len(records)))
                        frame = source / 'png' / f"{records[idx]['submission_id']:06}.png"
                        shutil.copyfile(frame, folder / f'{name}-{label}.png')
            else:
                if mode == 'fixed':
                    with gzip.open(source / records[0]['file']) as image:
                        to_png(image.read(), folder / f'{name}.png')
                else:
                    _extract_web_movie(folder, name, source, records)
            write(folder / f'{name}-receipt.json', {
                'source_revision': identity['revision'],
                'binary_sha256': identity['binary_sha256'],
                'cooked_root': identity['cooked_root'],
                'target': target,
                'mode': mode,
                'wind': wind,
                'adapter': ({'vendor': runtime['adapter'], 'backend': runtime['backend']}
                            if target == 'mac-metal' else manifest['gpu']),
                'records': records,
                'complete': manifest.get('complete', True),
                'diagnostics': runtime.get('vegetation'),
            })
        print(f'RETAINED {target} -> {folder}', flush=True)


def _extract_timing_arm(path, target, identity):
    manifest, runtime = read(path / 'manifest.json'), read(path / 'runtime.json')
    if not manifest.get('observer_only') or manifest.get('failure') or not runtime.get('complete'):
        raise ValueError(f'{path}: incomplete capture-off timing run')
    veg = runtime['vegetation']
    measure_from = None
    if target == 'mac-metal':
        samples = [
            {'submission': s['submission_id'], 'frame_ns': s['timed_pass_span_ns'],
             'passes_ns': dict(s['gpu_pass_ns'])}
            for s in runtime['gpu'] if s.get('timed_pass_span_ns') and s.get('gpu_pass_ns')
        ]
        load = manifest['system_load']
        load_1m = [load[f'{k}_load_1_5_15'][0] for k in ('before', 'after')]
        adapter = {'vendor': runtime['adapter'], 'backend': runtime['backend']}
        extent = runtime['extent']
    else:
        samples = [
            {'submission': s['submission'], 'frame_ns': s['frame_gpu_ns'], 'passes_ns': dict(s['pass_gpu_ns'])}
            for s in runtime['cost']['frames'] if s.get('frame_gpu_ns') and s.get('pass_gpu_ns')
        ]
        load_1m = [manifest[f'load_{k}'][0] for k in ('before', 'after')]
        measure_from = runtime.get('measure_from_submission')
        if not isinstance(measure_from, int):
            raise ValueError(f'{path}: Chrome timing run has no measurement window')
        adapter = {'devices': manifest['gpu']['gpu']['devices'],
                   'renderer': manifest['gpu']['gpu']['auxAttributes']['glRenderer']}
        extent = runtime['cloud_view']['extent']
    return {
        'source_revision': identity['revision'],
        'binary_sha256': identity['binary_sha256'],
        'cooked_root': veg['cooked_root'],
        'adapter': adapter,
        'viewport': extent,
        'capture_enabled': False,
        'load_1m': load_1m,
        'samples': samples,
        'draws': veg.get('draws'),
        'coverage': veg.get('coverage'),
        'submitted_mirrors': veg.get('submitted_mirrors'),
        **({'measure_from_submission': measure_from} if target != 'mac-metal' else {}),
    }


def pack(args):
    identities = {target: read(args.output / target / 'identity.json') for target in TARGETS}
    revs = {i['revision'] for i in identities.values()}
    if len(revs) != 1:
        raise ValueError(f'targets disagree on revision: {revs}')
    record = {
        'viewport': VIEWPORT,
        'revision': next(iter(revs)),
        'targets': {},
    }
    for target in TARGETS:
        tdir = args.output / target
        ident = identities[target]
        workloads = {}
        adapter = None
        for w in RIDGE_WORKLOADS:
            en = _extract_timing_arm(tdir / f'cost-{w}-enabled', target, ident)
            off = _extract_timing_arm(tdir / f'cost-{w}-off', target, ident)
            cov_run = read(tdir / f'cover-{w}' / 'runtime.json')
            # A missing observation stays missing: the checker refuses it.
            en['coverage'] = cov_run['vegetation'].get('coverage')
            adapter = en['adapter']
            workloads[w] = {'enabled': en, 'off': off}
        record['targets'][target] = {
            'adapter': adapter,
            'cooked_root': ident['cooked_root'],
            'binary_sha256': ident['binary_sha256'],
            'workloads': workloads,
        }
    args.record.parent.mkdir(parents=True, exist_ok=True)
    write(args.record, record)
    validate_ridge(record)
    print(f'PACKED & VALIDATED {args.record}', flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='cmd', required=True)

    p_run = sub.add_parser('run')
    p_run.add_argument('--target', choices=TARGETS, required=True)
    p_run.add_argument('--store', type=Path, required=True)
    p_run.add_argument('--output', type=Path, required=True)
    p_run.add_argument('--binary', type=Path)
    p_run.add_argument('--web-root', type=Path)
    p_run.add_argument('--group', choices=['all', 'visual', 'audit', 'cost'], default='all')
    p_run.add_argument('--take', action='append')

    p_ret = sub.add_parser('retain')
    p_ret.add_argument('--output', type=Path, required=True)
    p_ret.add_argument('--evidence', type=Path, required=True)
    p_ret.add_argument('--targets', nargs='+', choices=TARGETS, default=list(TARGETS))

    p_pack = sub.add_parser('pack')
    p_pack.add_argument('--output', type=Path, required=True)
    p_pack.add_argument('--record', type=Path, required=True)

    args = parser.parse_args()
    if args.cmd == 'run':
        run(args)
    elif args.cmd == 'retain':
        retain(args)
    else:
        pack(args)


if __name__ == '__main__':
    main()
