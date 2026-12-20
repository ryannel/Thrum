#!/usr/bin/env python3
"""VEGETATION WP20: a walking view keeps a stable stand across detail changes and half render
scale on Mac Metal and Chrome WebGPU.

The proving ground is the WP2 basin bank (`walk` and `walk-<pose>` vegetation modes): banded grass
tufts, two-tier understory shrubs, three-tier trees (needle geometry, cutout sprays, impostor) and
the basin mirror, under a 22.7-degree Sun (solar 15.8 h), at 1280x720 output.

`capture OUT --target T --arm before|after --take NAME` records one T2 take with the arm's build
(`BUILDS/<arm>/v1-game` or `BUILDS/<arm>/web`):

- `fixed-<pose>-<scale>`: one held pose (start, mid, bank, back) at 100, 67 or 50 percent;
- `walk-<scale>`: the realtime walk-and-turn route at `native`, `half` or `step`
  (100 -> 67 -> 50 -> 100 percent, stepping inside the route's holds), in crosswind;
- `cost-<scale>`: the same route capture-off at `native` or `half`, in still air.

`before` is the build at the pre-WP19 `thrum-asset-gpu` revision (`7a94a36c7^`) with the WP20
counters ported, `after` this checkout's. `analyse OUT --evidence DIR` reads every take and writes
DIR/record.json; `retain` copies frames, movies and receipts into DIR; `cost` compares the
capture-off takes and writes DIR/cost.json.
"""
import argparse
import gzip
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
VIEWPORT = [1280, 720]
SOLAR_HOURS = 15.8
POSES = ('start', 'mid', 'bank', 'back')
SCALES = ('100', '67', '50')
ARMS = ('native', 'half', 'step')
TARGETS = ('mac-metal', 'chrome-webgpu')
ROUTE_SECONDS = 25.0
# Held stretches of the route as (name, start, end) seconds, windowed to leave the stats a
# few frames to follow the pose. The stepped arm changes scale at 7, 13 and 20 s, so the bank,
# back and home holds each have a window either side of their step.
HOLDS = (
    ('start', 0.35, 0.95),
    ('bank-a', 6.35, 6.95), ('bank-b', 7.35, 7.95),
    ('back-a', 12.35, 12.95), ('back-b', 13.35, 13.95),
    ('home-a', 19.35, 19.95), ('home-b', 20.35, 20.95),
    ('end', 24.35, 24.95),
)
TIERS = ('tuft', 'shrub-full', 'shrub-reduced', 'tree-full', 'tree-reduced', 'tree-impostor', 'far-canopy')
# The walk's tuft band: 22 px of a 720-row reference at 0.256 m tall (0.512 m crown at scale 0.5).


def write(path, value):
    path.write_text(json.dumps(value, indent=1) + '\n')


def read(path):
    return json.loads(path.read_text())


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def store_root(store):
    head = (Path(store) / 'HEAD').read_bytes()
    if head[:8] != b'THRMHEAD':
        raise SystemExit(f'{store} is not a cooked store')
    return head[24:56].hex()


def take_spec(name):
    """(vegetation mode, T2 mode, render scale percent or arm, wind)."""
    parts = name.split('-')
    if parts[0] == 'fixed' and len(parts) == 3 and parts[1] in POSES and parts[2] in SCALES:
        return f'walk-{parts[1]}', 'fixed', int(parts[2]), 'still'
    if parts[0] == 'walk' and len(parts) == 2 and parts[1] in ARMS:
        return 'walk', 'realtime', parts[1], 'crosswind'
    if parts[0] == 'cost' and len(parts) == 2 and parts[1] in ('native', 'half'):
        return 'walk', 'observer', parts[1], 'still'
    raise SystemExit(f'unknown take {name}')


def take_dir(root, arm, target, take):
    return root.resolve() / arm / target / take


def capture(args):
    veg_mode, mode, scale, wind = take_spec(args.take)
    folder = args.output.resolve() / args.arm / args.target
    folder.mkdir(parents=True, exist_ok=True)
    output = folder / args.take
    if output.exists():
        shutil.rmtree(output)
    observer = mode == 'observer'
    build = args.builds.resolve() / args.arm
    env = os.environ.copy()
    params = folder / f'params-{args.take}.json'
    write(params, {'world.paused': True, 'sky.solar_time': SOLAR_HOURS})
    if args.target == 'mac-metal':
        env.update(THRUM_VEGETATION_PATH=veg_mode, THRUM_VEGETATION_WIND=wind, THRUM_CAPTURE_PASS_TIMINGS='on')
        cmd = [sys.executable, 'scripts/capture_v1_runtime.py', '--binary', str(build / 'v1-game'),
               '--store', str(args.store), '--scene', 'vegetation', '--output', str(output),
               '--extent', *map(str, VIEWPORT), '--recipe', 'portable', '--params', str(params),
               '--reconstruction', 'taau', '--mode', 'realtime' if observer else mode]
        if mode == 'fixed':
            cmd += ['--case', 'checkpoint', '--render-scale', str(scale)]
        else:
            take = folder / f'take-{args.take}.json'
            write(take, {'kind': 'vegetation_walk', 'scale': scale})
            cmd += ['--case', 'clouds-inspect', '--cloud-take', str(take), '--admission', 'wait']
        cmd.append('--observer-only' if observer else '--defer')
    else:
        attach = read(ROOT / 'examples/v1-game/routes/moving-v1.json')
        attach['cooked_root'] = store_root(args.store)
        attach['overlay'] = 'off'
        route_path = folder / 'attach.json'
        write(route_path, attach)
        view = {'extent': VIEWPORT, 'duration_seconds': ROUTE_SECONDS if mode != 'fixed' else 8,
                'params': {'sky.solar_time': SOLAR_HOURS}}
        if mode == 'fixed':
            view['render_scale'] = scale
        else:
            view['motion'] = {'kind': 'vegetation_walk', 'scale': scale}
        view_path = folder / f'view-{args.take}.json'
        write(view_path, view)
        cmd = ['node', 'scripts/capture_v1_browser.mjs', '--scene', 'vegetation',
               '--vegetation-store', str(args.store), '--web-root', str(build / 'web'),
               '--route-file', str(route_path), '--cloud-view', str(view_path),
               '--mode', 'realtime' if observer else mode, '--reconstruction', 'taau',
               '--foliage', veg_mode, '--wind', wind, '--output', str(output),
               '--control', 'off' if observer else 'ordinary', '--wasm-receipt', 'on']
    print(' '.join(cmd), flush=True)
    subprocess.run(cmd, cwd=ROOT, check=True, env=env)
    if args.target == 'mac-metal' and not observer:
        subprocess.run([sys.executable, 'scripts/capture_v1_runtime.py', '--output', str(output), '--finalize'],
                       cwd=ROOT, check=True)
    product = build / ('v1-game' if args.target == 'mac-metal' else 'web/v1_game_bg.wasm')
    write(output / 'wp20-identity.json', {
        'arm': args.arm, 'take': args.take, 'product_sha256': sha(product), 'cooked_root': store_root(args.store),
        'revision': (build / 'REVISION').read_text().strip() if (build / 'REVISION').exists() else None})


def frames_of(source, target):
    """The take's images in submission order: (seconds from the first, submission id, record)."""
    records = read(source / 'manifest.json')['records']
    key, scale = ('submit_ns', 1e9) if target == 'mac-metal' else ('submit_ms', 1e3)
    return [((r[key] - records[0][key]) / scale, r['submission_id'], r) for r in records]


def walk_series(source, target):
    """(route seconds, render scale percent, walk summary) for each submitted opportunity."""
    runtime = read(source / 'runtime.json')
    series = []
    for o in runtime['opportunities']:
        if target == 'mac-metal':
            edit = o.get('cloud_edit') or {}
            walk, at, scale = edit.get('walk'), o.get('scenario_ns', 0) / 1e9, edit.get('render_scale')
        else:
            walk, at = o.get('walk'), o.get('frame_ms', 0) / 1e3
            scale = (o.get('cloud_edit') or {}).get('render_scale')
        if walk is not None and o.get('submitted', True):
            series.append((at, scale, walk))
    return series


def counts(walk, key):
    """Per-tier `key` counts of one walk summary, in TIERS order."""
    tiers = walk.get('tiers', {})
    return [tiers.get(tier, {}).get(key, 0) for tier in TIERS]


def hold_counts(series):
    """For each hold window: the frames, the scales seen and every distinct per-tier count."""
    holds = {}
    for name, start, end in HOLDS:
        inside = [(scale, w) for at, scale, w in series if start <= at <= end]
        if not inside:
            continue
        distinct = {}
        for key in ('main', 'sun', 'mirror'):
            distinct[key] = sorted({tuple(counts(w, key)) for _, w in inside})
        holds[name] = {'frames': len(inside), 'scales': sorted({s for s, _ in inside if s is not None}),
                       **{key: [list(v) for v in values] for key, values in distinct.items()}}
    return holds


def realtime_metrics(source, target):
    series = walk_series(source, target)
    if not series:
        raise SystemExit(f'{source}: no walk reports')
    drops = [(at, w.get('whole_drops', 0)) for at, _, w in series if w.get('whole_drops', 0)]
    tuft = [w.get('tiers', {}).get('tuft', {}).get('main', 0) for _, _, w in series]
    # The largest one-frame fall of each tier's staged main count, as a fraction of the larger.
    falls = {}
    for k, tier in enumerate(TIERS):
        values = [counts(w, 'main')[k] for _, _, w in series]
        worst = (0.0, None)
        for i, (a, b) in enumerate(zip(values, values[1:])):
            if a > b and (a - b) / a > worst[0]:
                worst = ((a - b) / a, series[i + 1][0])
        falls[tier] = {'max_fall_fraction': worst[0], 'at_s': worst[1], 'min': min(values), 'max': max(values)}
    return {'reports': len(series), 'seconds': series[-1][0],
            'scales': sorted({s for _, s, _ in series if s is not None}),
            'whole_drop_frames': len(drops), 'whole_drops': sum(d for _, d in drops),
            'first_drops': drops[:8], 'tuft_main': {'min': min(tuft), 'max': max(tuft)},
            'falls': falls, 'holds': hold_counts(series),
            'terminal_fading_max': max(w.get('terminal_fading', 0) for _, _, w in series),
            'sun_double_casts_max': max(w.get('sun_double_casts', 0) for _, _, w in series),
            'sun_double_cast_frames': sum(1 for _, _, w in series if w.get('sun_double_casts', 0)),
            'transition_overlap_max': max(w.get('transition_overlap', 0) for _, _, w in series)}


def fixed_row(source):
    runtime = read(source / 'runtime.json')
    veg = runtime['vegetation']
    walk = veg.get('walk') or {}
    return {'main': counts(walk, 'main'), 'sun': counts(walk, 'sun'), 'mirror': counts(walk, 'mirror'),
            'fading': counts(walk, 'fading'), 'whole_drops': walk.get('whole_drops'),
            'sun_double_casts': walk.get('sun_double_casts'),
            'reference_height_px': walk.get('reference_height_px'),
            'draws': veg.get('draws'), 'mirrors': veg.get('submitted_mirrors'),
            'identity': read(source / 'wp20-identity.json')}


def analyse(args):
    """Measure every captured take and write record.json beside the evidence."""
    record = {'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
              'tiers': TIERS, 'holds': HOLDS, 'solar_hours': SOLAR_HOURS, 'targets': {}}
    for target in TARGETS:
        for arm in ('before', 'after'):
            fixed, moving = {}, {}
            for pose in POSES:
                for scale in SCALES:
                    source = take_dir(args.output, arm, target, f'fixed-{pose}-{scale}')
                    if (source / 'manifest.json').exists():
                        fixed.setdefault(pose, {})[scale] = fixed_row(source)
            for scale in ARMS:
                source = take_dir(args.output, arm, target, f'walk-{scale}')
                if (source / 'manifest.json').exists():
                    moving[scale] = realtime_metrics(source, target) | {
                        'identity': read(source / 'wp20-identity.json')}
            if fixed or moving:
                record['targets'].setdefault(target, {})[arm] = {'fixed': fixed, 'realtime': moving}
            for pose, rows in fixed.items():
                for scale, row in rows.items():
                    print(f"{target:13} {arm:6} {pose:5} {scale:>3}% main {row['main']} sun {row['sun']} "
                          f"mirror {row['mirror']}")
            for scale, row in moving.items():
                print(f"{target:13} {arm:6} walk-{scale:6} {row['reports']} reports, drops {row['whole_drops']} "
                      f"in {row['whole_drop_frames']} frames, tufts {row['tuft_main']}, scales {row['scales']}")
    args.evidence.mkdir(parents=True, exist_ok=True)
    write(args.evidence / 'record.json', record)


def to_png(raw_gz, png):
    with gzip.open(raw_gz) as image:
        data = image.read()
    subprocess.run(['ffmpeg', '-y', '-v', 'error', '-f', 'rawvideo', '-pixel_format', 'rgba', '-video_size',
                    'x'.join(map(str, VIEWPORT)), '-i', 'pipe:0', str(png)], input=data, check=True)


def retain(args):
    """Copy fixed frames, movies, contact strips and receipts into the evidence folder."""
    sys.path.insert(0, str(ROOT / 'scripts'))
    import prove_vegetation_stand
    prove_vegetation_stand.landmarks = lambda records, key, units: {}
    evidence = args.evidence.resolve()
    for target in TARGETS:
        for arm in ('before', 'after'):
            folder = evidence / target / arm
            takes = [f'fixed-{p}-{s}' for p in POSES for s in SCALES] + [f'walk-{s}' for s in ARMS]
            for take in takes:
                source = take_dir(args.output, arm, target, take)
                if not (source / 'manifest.json').exists():
                    continue
                folder.mkdir(parents=True, exist_ok=True)
                manifest = read(source / 'manifest.json')
                frames = frames_of(source, target)
                if take.startswith('fixed-'):
                    _, sid, rec = frames[-1]
                    png = folder / f'{take}.png'
                    if target == 'mac-metal':
                        shutil.copyfile(source / 'png' / f'{sid:06}.png', png)
                    else:
                        to_png(source / rec['file'], png)
                elif target == 'mac-metal':
                    shutil.copyfile(source / 'preview-1x.mp4', folder / f'{take}.mp4')
                else:
                    prove_vegetation_stand.web_movie(folder, take, source, [r for _, _, r in frames])
                write(folder / f'{take}-receipt.json', {
                    'take': take, 'arm': arm, 'target': target, 'source_revision': manifest.get('source_revision'),
                    'complete': manifest.get('complete'), 'records': len(frames),
                    'identity': read(source / 'wp20-identity.json')})
            for pose in POSES:
                inputs = [folder / f'fixed-{pose}-{s}.png' for s in SCALES if (folder / f'fixed-{pose}-{s}.png').exists()]
                if len(inputs) < 2:
                    continue
                cmd = ['ffmpeg', '-y', '-v', 'error']
                for path in inputs:
                    cmd += ['-i', str(path)]
                stack = ''.join(f'[{i}]' for i in range(len(inputs)))
                subprocess.run(cmd + ['-filter_complex', f'{stack}vstack=inputs={len(inputs)}',
                                      str(folder / f'fixed-{pose}-scales.png')], check=True)
            print(folder)


def arm_cost(path, target):
    """Capture-off medians over every timed frame of the route.

    The per-pass GPU timers of one frame overlap on Apple GPUs, so their sum is not a duration: the
    Sun and foliage figures are the largest reading of each kind of pass in each frame.
    """
    manifest, runtime = read(path / 'manifest.json'), read(path / 'runtime.json')
    if target == 'mac-metal':
        if not manifest.get('observer_only') or manifest.get('failure') or not runtime['complete']:
            raise SystemExit(f'{path}: incomplete capture-off take')
        frames = [(s['timed_pass_span_ns'], dict(s['gpu_pass_ns']), s.get('render_cpu_ns')) for s in runtime['gpu']
                  if s['timed_pass_span_ns'] and s['gpu_pass_ns']]
        load = [manifest['system_load'][f'{k}_load_1_5_15'][0] for k in ('before', 'after')]
        veg = runtime.get('vegetation') or {}
    else:
        frames = [(s['frame_gpu_ns'], dict(s['pass_gpu_ns']), s.get('render_cpu_ns')) for s in runtime['cost']['frames']
                  if s['frame_gpu_ns']]
        load = [manifest[f'load_{k}'][0] for k in ('before', 'after')]
        veg = runtime.get('vegetation') or {}
    if len(frames) < 24:
        raise SystemExit(f'{path}: only {len(frames)} timed frames')
    median = lambda xs: sorted(xs)[len(xs) // 2]
    largest = lambda passes, prefix: max([(v or 0) for k, v in passes.items() if k.startswith(prefix)] or [0])
    sun = [largest(p, 'synthetic Sun') for _, p, _ in frames]
    opaque = [largest(p, 'synthetic forward opaque') for _, p, _ in frames]
    cpu = [c for _, _, c in frames]
    if any(c is None or not math.isfinite(c) or c <= 0 for c in cpu):
        raise SystemExit(f'{path}: missing CPU render time on a timed frame')
    names = sorted({k for _, p, _ in frames for k in p})
    walk = veg.get('walk') or {}
    return {'frames': len(frames), 'frame_ms': median([f for f, _, _ in frames]) / 1e6,
            'sun_span_ms': median(sun) / 1e6, 'opaque_ms': median(opaque) / 1e6,
            'cpu_render_ms': median(cpu) / 1e6, 'pass_names': names,
            'load_1m': load, 'revision': manifest.get('source_revision'),
            'final_instances': {k: walk.get(k) for k in ('instances', 'impostor_instances', 'sun_casters',
                                                         'transition_overlap', 'terminal_fading')},
            'identity': read(path / 'wp20-identity.json')}


# What the tripwire reads per target, as for WP21: Apple GPU pass intervals overlap (docs/CAPTURE.md),
# so both gate CPU render (including staging) and the whole-frame span. Chrome also gates
# the largest Sun and forward-opaque pass readings.
TRIPWIRE_KEYS = {'mac-metal': ('frame_ms', 'cpu_render_ms'),
                 'chrome-webgpu': ('frame_ms', 'cpu_render_ms', 'sun_span_ms', 'opaque_ms')}
READINGS = ('frame_ms', 'sun_span_ms', 'opaque_ms', 'cpu_render_ms')
RULE = ('canopy collapse tripwire on matched runs (DESIGN.md), each reading the lowest of its repeats on a shared '
        'machine: after <= 1.5 x control + 1 ms. Matched workload: after half against after native (the same '
        'staged plants), which shows what render scale adds. Before against after at native: whole frame, CPU '
        'render and forward opaque as read, the Sun pass per staged Sun caster (WP19 keeps root-sinking tufts the '
        'before arm cut at its floor). Before half is not a matched run: it is the dropout under test, so its pair '
        'is recorded, not gated.')


def tripwire(failures, label, control, after, scale=1.0):
    """Fail when `after` exceeds 1.5 x `control` + 1 ms; `scale` converts the control to the after workload."""
    if after > 1.5 * control * scale + 1.0:
        failures.append(f'{label}: {control:.2f} -> {after:.2f} ms'
                        + (f' (control x {scale:.2f} for workload)' if scale != 1.0 else ''))


def cost(args):
    """Capture-off before and after walks per target and scale; fail only on a collapse of a matched run.

    Each arm may be taken several times (OUTPUT and every `--also` root). A shared machine's load only
    adds time, so each reading is the lowest of the repeats. All repeats are recorded.
    """
    roots = [args.output] + list(args.also or [])
    result = {'rule': RULE, 'targets': {}, 'failures': []}
    for target in ([args.target] if args.target else TARGETS):
        pairs = {}
        for scale in ('native', 'half'):
            pair = {}
            for arm in ('before', 'after'):
                takes = [take_dir(root, arm, target, f'cost-{scale}') for root in roots]
                # A take that ended early (no runtime record) is no measurement.
                runs = [arm_cost(t, target) for t in takes
                        if (t / 'manifest.json').exists() and (t / 'runtime.json').exists()]
                if runs:
                    best = min(runs, key=lambda r: r['frame_ms'])
                    lowest = {k: min(r[k] for r in runs) for k in READINGS}
                    pair[arm] = best | lowest | {'repeats': [{k: r[k] for k in (*READINGS, 'load_1m')} for r in runs]}
            if len(pair) == 2:
                pairs[scale] = pair
                result['targets'].setdefault(target, {})[scale] = pair
                print(target, scale, {arm: ({k: v[k] and round(v[k], 2) for k in READINGS}, len(v['repeats']))
                                      for arm, v in pair.items()})
        if set(pairs) != {'native', 'half'}:
            result['failures'].append(f'{target}: missing a cost arm')
            continue
        native, half = pairs['native'], pairs['half']
        for key in TRIPWIRE_KEYS[target]:
            tripwire(result['failures'], f'{target} after half against after native {key}',
                     native['after'][key], half['after'][key])
            if key == 'sun_span_ms':
                casters = [native[arm]['final_instances']['sun_casters'] for arm in ('before', 'after')]
                tripwire(result['failures'], f'{target} native {key} per Sun caster', native['before'][key],
                         native['after'][key], casters[1] / max(1, casters[0]))
            else:
                tripwire(result['failures'], f'{target} native {key}', native['before'][key], native['after'][key])
    args.evidence.mkdir(parents=True, exist_ok=True)
    write(args.evidence / 'cost.json', result)
    if result['failures']:
        raise SystemExit(f"cost collapse: {result['failures']}")


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['capture', 'analyse', 'retain', 'cost'])
    parser.add_argument('output', type=Path)
    parser.add_argument('--target', choices=TARGETS)
    parser.add_argument('--arm', choices=['before', 'after'])
    parser.add_argument('--take')
    parser.add_argument('--store', type=Path,
                        help='store produced by examples/v1-game/assets/forest-family-source/restore.py')
    parser.add_argument('--builds', type=Path, default=Path('tmp/wp20/builds'))
    parser.add_argument('--also', type=Path, action='append', help='further capture roots of repeated cost takes')
    parser.add_argument('--evidence', type=Path, default=Path('.orchestrate/evidence/VEGETATION/WP20'))
    opts = parser.parse_args()
    {'capture': capture, 'analyse': analyse, 'retain': retain, 'cost': cost}[opts.action](opts)
