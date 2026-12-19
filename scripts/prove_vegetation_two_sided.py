#!/usr/bin/env python3
"""VEGETATION WP9: record the two-sided proofs on this revision.

`record OUT` runs the CPU trace cases and the cooked-view Metal case on the
fixed shader, then on two mutations of the shared forward material (the old
front-face-only exclusion and a sign flip on N.V), each of which the Metal case
must refuse, then restores the source and writes OUT/record.json. Run it under
the orchestrate gpu lock. The source is restored even on failure.

`stage OUT --cooker BIN` cooks the WP1 stand's generated plants with the white
card row into OUT/store. `capture` records one proving-ground take on a target
(the routes and capture-off cost holds below), `retain` copies movies and
landmark frames into the evidence folder, and `cost` compares the before and
after capture-off arms as a tripwire.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
SHADER = ROOT / 'crates/thrum-render/src/synthetic/forward/material_lighting.wgsl'
FIXED = '    if front_facing || scene_two_sided_material {\n'
MUTATIONS = {
    # WP1's exclusion: only one-sided front faces are lifted.
    'old-guard': ('    if front_facing && !scene_two_sided_material {\n',),
    # Reflect a two-sided normal that points away from V instead of lifting it.
    'sign-flip': ('    if scene_two_sided_material && dot(n,v) < 0.0 { n = -n; }\n'
                  '    if front_facing && !scene_two_sided_material {\n',),
}
CPU_FILTER = 'cooked_view_gpu::two_sided_trace'
METAL_CASE = 'cooked_view_gpu::a_cooked_view_matches_the_ordinary_camera_on_each_draw_path'
TRACE = re.compile(r'^(Opaque|Cutout) (front|rear): (Ok|Err)\((.*)\); flat-normal coverage (\d+) of (\d+) samples$')
TIMING = re.compile(r'^(\d+) poses, (\d+) arms, (\d+) px; drawn in ([\d.]+) s, judged in ([\d.]+) s$')


def cargo(filter_, env=None, report=None):
    import os
    environment = dict(os.environ, THRUM_REQUIRE_GPU='1', **(env or {}))
    if report:
        environment['THRUM_TWO_SIDED_REPORT'] = str(report)
    command = ['cargo', 'test', '--locked', '-p', 'thrum-asset-gpu', '--test', 'it', filter_, '--', '--nocapture']
    began = time.monotonic()
    done = subprocess.run(command, cwd=ROOT, env=environment, capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr, time.monotonic() - began


def parse(log):
    traces, timing = {}, None
    for line in log.splitlines():
        if m := TRACE.match(line.strip()):
            traces[f'{m[1]} {m[2]}'] = {'verdict': m[3], 'detail': m[4],
                                       'flat_coverage': int(m[5]), 'samples': int(m[6])}
        elif m := TIMING.match(line.strip()):
            timing = {'poses': int(m[1]), 'arms': int(m[2]), 'side_px': int(m[3]),
                      'drawn_s': float(m[4]), 'judged_s': float(m[5])}
    return traces, timing


def record(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    original = SHADER.read_text()
    if FIXED not in original:
        raise SystemExit('the fixed lift is not in the shared forward material')
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    dirty = subprocess.run(['git', 'diff', '--quiet', 'HEAD', '--', 'crates', 'scripts'], cwd=ROOT).returncode
    if dirty:
        raise SystemExit('commit the source first: the record names a revision')
    result = {'revision': revision, 'shader_sha256': hashlib.sha256(original.encode()).hexdigest(),
              'metal_case': METAL_CASE, 'cpu_filter': CPU_FILTER, 'runs': {}}
    code, log, seconds = cargo(CPU_FILTER)
    (out / 'cpu.log').write_text(log)
    passed = re.findall(r'^test (\S+) \.\.\. ok$', log, re.M)
    result['runs']['cpu'] = {'exit': code, 'passed': passed, 'seconds': round(seconds, 2)}
    # Warm once so the timed run measures the case, not the build.
    cargo(METAL_CASE)
    code, log, seconds = cargo(METAL_CASE, report=out / 'fixed')
    (out / 'metal-fixed.log').write_text(log)
    traces, timing = parse(log)
    case_s = re.search(r'finished in ([\d.]+)s', log)
    result['runs']['fixed'] = {'exit': code, 'traces': traces, 'timing': timing,
                               'case_seconds': float(case_s[1]) if case_s else None}
    try:
        for name, (replacement,) in MUTATIONS.items():
            SHADER.write_text(original.replace(FIXED, replacement))
            code, log, seconds = cargo(METAL_CASE, report=out / name)
            (out / f'metal-{name}.log').write_text(log)
            traces, timing = parse(log)
            refused = 'two-sided foliage lost its smooth lighting' in log
            result['runs'][name] = {'exit': code, 'traces': traces, 'timing': timing, 'refused': refused}
    finally:
        SHADER.write_text(original)
    (out / 'record.json').write_text(json.dumps(result, indent=1) + '\n')
    print(json.dumps({k: (v['exit'], v.get('refused')) for k, v in result['runs'].items()}))


VIEWPORT = [1280, 720]
SOLAR_HOURS = 17.28
ARMS = ('cutout', 'geometry')
ROUTES = ('turn-left', 'turn-right', 'upward', 'white-orbit')
ROUTE_SECONDS = {'white-orbit': 14, 'turn-left': 9, 'turn-right': 9, 'upward': 9}
COST_SECONDS = 12
LANDMARKS = {'white-orbit': (1.0, 2.5, 3.5, 4.0, 5.5, 7.0, 8.5, 9.5, 10.0, 11.5),
             'turn-left': (1.0, 3.0, 4.5, 6.0, 8.5), 'turn-right': (1.0, 3.0, 4.5, 6.0, 8.5),
             'upward': (1.0, 3.0, 4.5, 6.0, 8.5)}


def write(path, value):
    path.write_text(json.dumps(value, indent=1) + '\n')


def read(path):
    return json.loads(path.read_text())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def stage(args):
    import shutil
    out = args.output.resolve()
    source = out / 'source'
    if source.exists():
        raise SystemExit(f'{source} exists')
    for kind in ('meshes', 'textures'):
        shutil.copytree(ROOT / 'examples/v1-game/assets/vegetation' / kind, source / kind)
    subprocess.run([sys.executable, ROOT / 'examples/v1-game/assets/two-sided-card/make_card.py', source], check=True)
    subprocess.run([args.cooker.resolve(), 'cook', source, out / 'store'], check=True)
    print(out / 'store')


def take_spec(name):
    """`<arm>-<route>` for a visual take or `cost-<arm>` for a capture-off hold."""
    if name.startswith('cost-'):
        arm = name.removeprefix('cost-')
        route = None
    else:
        arm, route = name.split('-', 1)
    if arm not in ARMS or (route is not None and route not in ROUTES):
        raise SystemExit(f'unknown take {name}')
    return arm, route


def capture(args):
    import os
    arm, route = take_spec(args.take)
    target = args.output.resolve() / args.target
    target.mkdir(parents=True, exist_ok=True)
    output = target / args.take
    if output.exists():
        raise SystemExit(f'{output} exists')
    observer = route is None
    seconds = COST_SECONDS if observer else ROUTE_SECONDS[route]
    params = target / 'params.json'
    write(params, {'world.paused': True, 'sky.solar_time': SOLAR_HOURS})
    foliage = f'two-sided-{arm}'
    env = os.environ.copy()
    if args.target == 'mac-metal':
        take = target / f'{args.take}.take.json'
        write(take, {'kind': 'vegetation_hold'} if observer else {'kind': 'vegetation_two_sided', 'route': route})
        env.update(THRUM_VEGETATION_PATH=foliage, THRUM_VEGETATION_WIND='crosswind',
                   THRUM_CAPTURE_PASS_TIMINGS='on')
        cmd = [sys.executable, 'scripts/capture_v1_runtime.py', '--binary', str(args.binary),
               '--store', str(args.store), '--scene', 'vegetation', '--output', str(output),
               '--extent', *map(str, VIEWPORT), '--recipe', 'portable', '--params', str(params),
               '--reconstruction', 'taau', '--mode', 'realtime', '--case', 'clouds-inspect',
               '--cloud-take', str(take), '--admission', 'wait']
        cmd.append('--observer-only' if observer else '--defer')
    else:
        route_path = target / 'attach.json'
        attach = read(ROOT / 'examples/v1-game/routes/moving-v1.json')
        attach['cooked_root'] = store_root(args.store)
        attach['overlay'] = 'off'
        write(route_path, attach)
        view_path = target / f'{args.take}.view.json'
        view = {'extent': VIEWPORT, 'duration_seconds': seconds, 'params': {'sky.solar_time': SOLAR_HOURS}}
        if not observer:
            view['motion'] = {'kind': 'vegetation_two_sided', 'route': route}
        write(view_path, view)
        cmd = ['node', 'scripts/capture_v1_browser.mjs', '--scene', 'vegetation',
               '--vegetation-store', str(args.store), '--web-root', str(args.web_root),
               '--route-file', str(route_path), '--cloud-view', str(view_path),
               '--mode', 'realtime', '--reconstruction', 'taau', '--foliage', foliage,
               '--wind', 'crosswind', '--output', str(output),
               '--control', 'off' if observer else 'ordinary', '--wasm-receipt', 'on']
    print(' '.join(cmd), flush=True)
    subprocess.run(cmd, cwd=ROOT, check=True, env=env)
    if args.target == 'mac-metal' and not observer:
        subprocess.run([sys.executable, 'scripts/capture_v1_runtime.py', '--output', str(output), '--finalize'],
                       cwd=ROOT, check=True)


def store_root(store):
    import struct
    head = (Path(store) / 'HEAD').read_bytes()
    if head[:8] != b'THRMHEAD':
        raise SystemExit(f'{store} is not a cooked store')
    return head[24:56].hex()


def retain(args):
    import gzip
    import shutil
    sys.path.insert(0, str(ROOT / 'scripts'))
    from prove_vegetation_stand import to_png
    source_root = args.output.resolve()
    evidence = args.evidence.resolve()
    for target in ('mac-metal', 'chrome-webgpu'):
        for arm in ARMS:
            for route in ROUTES:
                name = f'{arm}-{route}'
                source = source_root / target / name
                if not (source / 'manifest.json').exists():
                    continue
                manifest = read(source / 'manifest.json')
                records = manifest['records']
                if not manifest.get('complete') or not records:
                    raise SystemExit(f'{source}: incomplete take')
                folder = evidence / target
                folder.mkdir(parents=True, exist_ok=True)
                key, scale = ('submit_ns', 1e9) if target == 'mac-metal' else ('submit_ms', 1e3)
                origin = records[0][key]
                for at in LANDMARKS[route]:
                    index = min(range(len(records)), key=lambda i: abs(records[i][key] - origin - at * scale))
                    png = folder / f'{name}-{at:04.1f}s.png'
                    if target == 'mac-metal':
                        shutil.copyfile(source / 'png' / f"{records[index]['submission_id']:06}.png", png)
                    else:
                        with gzip.open(source / records[index]['file']) as image:
                            to_png(image.read(), png)
                if target == 'mac-metal':
                    shutil.copyfile(source / 'preview-1x.mp4', folder / f'{name}.mp4')
                else:
                    from prove_vegetation_stand import web_movie
                    import prove_vegetation_stand
                    prove_vegetation_stand.landmarks = lambda records, key, units: {}
                    web_movie(folder, name, source, records)
                write(folder / f'{name}-receipt.json', {
                    'take': name, 'target': target, 'source_revision': manifest['source_revision'],
                    'mode': manifest.get('mode'), 'records': len(records), 'complete': manifest['complete'],
                })
                print(folder / name)


def arm_cost(path, target):
    manifest, runtime = read(path / 'manifest.json'), read(path / 'runtime.json')
    if not manifest.get('observer_only') or manifest.get('failure') or not runtime['complete']:
        raise SystemExit(f'{path}: incomplete capture-off arm')
    if target == 'mac-metal':
        frames = [(s['timed_pass_span_ns'], dict(s['gpu_pass_ns'])) for s in runtime['gpu']
                  if s['timed_pass_span_ns'] and s['gpu_pass_ns']]
        load = [manifest['system_load'][f'{k}_load_1_5_15'][0] for k in ('before', 'after')]
    else:
        frames = [(s['frame_gpu_ns'], dict(s['pass_gpu_ns'])) for s in runtime['cost']['frames'] if s['frame_gpu_ns']]
        load = [manifest[f'load_{k}'][0] for k in ('before', 'after')]
    frames = frames[-120:]
    if len(frames) < 24:
        raise SystemExit(f'{path}: only {len(frames)} timed frames')
    median = lambda xs: sorted(xs)[len(xs) // 2]
    foliage = [sum(v for k, v in passes.items() if 'foliage' in k.lower() or 'opaque' in k.lower())
               for _, passes in frames]
    return {'frames': len(frames), 'frame_ms': median([f for f, _ in frames]) / 1e6,
            'opaque_and_foliage_ms': median(foliage) / 1e6, 'load_1m': load,
            'revision': manifest.get('source_revision'),
            'pass_names': sorted({k for _, passes in frames for k in passes})}


def cost(args):
    """Before and after capture-off arms on both targets; fail only on a collapse or a gap."""
    result = {'rule': 'tripwire: after median <= 1.5 x before + 1 ms, per arm, per target', 'targets': {}}
    failures = []
    for target in ('mac-metal', 'chrome-webgpu'):
        for arm in ARMS:
            pair = {}
            for side, root in (('before', args.before), ('after', args.after)):
                pair[side] = arm_cost(root.resolve() / target / f'cost-{arm}', target)
            for key in ('frame_ms', 'opaque_and_foliage_ms'):
                before, after = pair['before'][key], pair['after'][key]
                if after > 1.5 * before + 1.0:
                    failures.append(f'{target} {arm} {key}: {before:.2f} -> {after:.2f} ms')
            result['targets'].setdefault(target, {})[arm] = pair
    result['failures'] = failures
    args.evidence.mkdir(parents=True, exist_ok=True)
    write(args.evidence / 'cost.json', result)
    for target, arms in result['targets'].items():
        for arm, pair in arms.items():
            print(target, arm, {side: (round(v['frame_ms'], 2), round(v['opaque_and_foliage_ms'], 2), v['load_1m'])
                                for side, v in pair.items()})
    if failures:
        raise SystemExit(f'cost collapse: {failures}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['record', 'stage', 'capture', 'retain', 'cost'])
    parser.add_argument('output', type=Path)
    parser.add_argument('--cooker', type=Path)
    parser.add_argument('--target', choices=['mac-metal', 'chrome-webgpu'])
    parser.add_argument('--take')
    parser.add_argument('--store', type=Path)
    parser.add_argument('--binary', type=Path, default=Path('target/release/v1-game'))
    parser.add_argument('--web-root', type=Path, default=Path('target/v1-game-web-proving'))
    parser.add_argument('--evidence', type=Path, default=Path('.orchestrate/evidence/VEGETATION/WP9'))
    parser.add_argument('--before', type=Path)
    parser.add_argument('--after', type=Path)
    opts = parser.parse_args()
    {'record': record, 'stage': stage, 'capture': capture, 'retain': retain, 'cost': cost}[opts.action](opts)
