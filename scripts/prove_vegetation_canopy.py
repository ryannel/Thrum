#!/usr/bin/env python3
"""VEGETATION WP21: canopy shade across centimetre steps and turns on Mac Metal and Chrome WebGPU.

`capture OUT --target T --arm before|after --take NAME` records one T2 take of the WP2 trail
beside a close spruce under a 22.7-degree Sun (solar 15.8 h): `fixed-<pose>` holds one pose
(`canopy-<pose>`), `nudge`, `walk` and `look` are realtime routes, `cost-look` runs the look
route capture-off and `cost` holds the base pose capture-off. `before` is a build with the WP21
fix reverse-applied, `after` this checkout's. `analyse OUT --evidence DIR` measures lit-floor
luminance and staged Sun casters for every take and writes DIR/record.json; `retain` copies
frames and movies into DIR; `cost` compares the capture-off takes and writes DIR/cost.json.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
VIEWPORT = [1280, 720]
SOLAR_HOURS = 15.8
POSES = ('base', 'fwd06', 'fwd12', 'return', 'back06', 'back12', 'side06', 'side12')
ROUTES = {'nudge': 13, 'walk': 14, 'look': 14}
TARGETS = ('mac-metal', 'chrome-webgpu')
# The lit trail in the lower view, where the close spruce's shadow falls: x0, y0, x1, y1 of 1280x720.
FLOOR = (0, 400, 1280, 720)
# Luminance is measured on a quarter-size grey image.
SMALL = (320, 180)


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
    if name.startswith('fixed-') and name.removeprefix('fixed-') in POSES:
        return f"canopy-{name.removeprefix('fixed-')}", 'fixed', None
    if name in ROUTES:
        return 'canopy', 'realtime', name
    if name == 'cost':
        return 'canopy-base', 'observer', None
    if name == 'cost-look':
        return 'canopy', 'observer', 'look'
    raise SystemExit(f'unknown take {name}')


def capture(args):
    arm_mode, mode, route = take_spec(args.take)
    folder = args.output.resolve() / args.arm / args.target
    folder.mkdir(parents=True, exist_ok=True)
    output = folder / args.take
    if output.exists():
        shutil.rmtree(output)
    observer = mode == 'observer'
    wind = 'still' if mode != 'realtime' else 'crosswind'
    build = args.builds.resolve() / args.arm
    env = os.environ.copy()
    params = folder / f'params-{args.take}.json'
    write(params, {'world.paused': True, 'sky.solar_time': SOLAR_HOURS})
    if args.target == 'mac-metal':
        env.update(THRUM_VEGETATION_PATH=arm_mode, THRUM_VEGETATION_WIND=wind, THRUM_CAPTURE_PASS_TIMINGS='on')
        cmd = [sys.executable, 'scripts/capture_v1_runtime.py', '--binary', str(build / 'v1-game'),
               '--store', str(args.store), '--scene', 'vegetation', '--output', str(output),
               '--extent', *map(str, VIEWPORT), '--recipe', 'portable', '--params', str(params),
               '--reconstruction', 'taau', '--mode', 'realtime' if observer else mode]
        if mode == 'fixed':
            cmd += ['--case', 'checkpoint']
        else:
            take = folder / f'take-{args.take}.json'
            write(take, {'kind': 'vegetation_canopy', 'route': route} if route else {'kind': 'vegetation_hold'})
            cmd += ['--case', 'clouds-inspect', '--cloud-take', str(take), '--admission', 'wait']
        cmd.append('--observer-only' if observer else '--defer')
    else:
        attach = read(ROOT / 'examples/v1-game/routes/moving-v1.json')
        attach['cooked_root'] = store_root(args.store)
        attach['overlay'] = 'off'
        route_path = folder / 'attach.json'
        write(route_path, attach)
        view = {'extent': VIEWPORT, 'duration_seconds': ROUTES.get(route, 8), 'params': {'sky.solar_time': SOLAR_HOURS}}
        if route:
            view['motion'] = {'kind': 'vegetation_canopy', 'route': route}
        view_path = folder / f'view-{args.take}.json'
        write(view_path, view)
        cmd = ['node', 'scripts/capture_v1_browser.mjs', '--scene', 'vegetation',
               '--vegetation-store', str(args.store), '--web-root', str(build / 'web'),
               '--route-file', str(route_path), '--cloud-view', str(view_path),
               '--mode', 'realtime' if observer else mode, '--reconstruction', 'taau',
               '--foliage', arm_mode, '--wind', wind, '--output', str(output),
               '--control', 'off' if observer else 'ordinary', '--wasm-receipt', 'on']
    print(' '.join(cmd), flush=True)
    subprocess.run(cmd, cwd=ROOT, check=True, env=env)
    if args.target == 'mac-metal' and not observer:
        subprocess.run([sys.executable, 'scripts/capture_v1_runtime.py', '--output', str(output), '--finalize'],
                       cwd=ROOT, check=True)
    product = build / ('v1-game' if args.target == 'mac-metal' else 'web/v1_game_bg.wasm')
    write(output / 'wp21-identity.json', {'arm': args.arm, 'take': args.take, 'product_sha256': sha(product),
                                          'cooked_root': store_root(args.store),
                                          'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()})


def take_dir(root, arm, target, take):
    return root.resolve() / arm / target / take


def frames_of(source, target):
    """The take's images in submission order: (seconds from the first, submission id, record)."""
    records = read(source / 'manifest.json')['records']
    key, scale = ('submit_ns', 1e9) if target == 'mac-metal' else ('submit_ms', 1e3)
    return [((r[key] - records[0][key]) / scale, r['submission_id'], r) for r in records]


def floor_luma(source, target, frames):
    """Mean grey level (0-255) of the FLOOR rectangle in each frame, decoded by one ffmpeg."""
    width, height = SMALL
    x0, y0, x1, y1 = (FLOOR[0] * width // VIEWPORT[0], FLOOR[1] * height // VIEWPORT[1],
                      FLOOR[2] * width // VIEWPORT[0], FLOOR[3] * height // VIEWPORT[1])
    scale = ['-vf', f'scale={width}:{height}:flags=area,format=gray', '-f', 'rawvideo', '-pix_fmt', 'gray', 'pipe:1']
    if target == 'mac-metal':
        listing = source / 'wp21-frames.ffconcat'
        listing.write_text('ffconcat version 1.0\n' + ''.join(
            f"file 'png/{sid:06}.png'\nduration 0.0166\n" for _, sid, _ in frames))
        raw = subprocess.run(['ffmpeg', '-v', 'error', '-f', 'concat', '-safe', '0', '-i', str(listing),
                              '-fps_mode', 'passthrough', *scale], capture_output=True, check=True).stdout
        listing.unlink()
    else:
        import threading
        process = subprocess.Popen(['ffmpeg', '-v', 'error', '-f', 'rawvideo', '-pixel_format', 'rgba',
                                    '-video_size', 'x'.join(map(str, VIEWPORT)), '-i', 'pipe:0', *scale],
                                   stdin=subprocess.PIPE, stdout=subprocess.PIPE)

        def feed():
            for _, _, record in frames:
                with gzip.open(source / record['file']) as image:
                    shutil.copyfileobj(image, process.stdin)
            process.stdin.close()
        writer = threading.Thread(target=feed)
        writer.start()
        raw = process.stdout.read()
        writer.join()
        if process.wait():
            raise SystemExit(f'{source}: could not decode frames')
    size = width * height
    if len(raw) != size * len(frames):
        raise SystemExit(f'{source}: decoded {len(raw) // size} of {len(frames)} frames')
    out = []
    for index in range(len(frames)):
        image = raw[index * size:(index + 1) * size]
        total = sum(sum(image[y * width + x0:y * width + x1]) for y in range(y0, y1))
        out.append(total / ((x1 - x0) * (y1 - y0)))
    return out


def caster_series(source, target):
    """Staged Sun casters the game reported at each opportunity: (seconds, casters)."""
    runtime = read(source / 'runtime.json')
    series = []
    for o in runtime['opportunities']:
        if target == 'mac-metal':
            value, at = (o.get('cloud_edit') or {}).get('sun_casters'), o.get('scenario_ns', 0) / 1e9
        else:
            value, at = o.get('sun_casters'), o.get('frame_ms', 0) / 1e3
        if value is not None and o.get('submitted', True):
            series.append((at, value))
    return series


def realtime_metrics(source, target):
    frames = frames_of(source, target)
    luma = floor_luma(source, target, frames)
    steps = [(abs(b - a), frames[i + 1][0]) for i, (a, b) in enumerate(zip(luma, luma[1:]))]
    worst = max(steps)
    casters = caster_series(source, target)
    values = [v for _, v in casters]
    drops = [((a - b) / a if a else 0.0, casters[i + 1][0]) for i, (a, b) in enumerate(zip(values, values[1:]))]
    worst_drop = max(drops)
    return {'frames': len(frames), 'seconds': frames[-1][0],
            'floor_luma': {'min': min(luma), 'max': max(luma), 'max_frame_step': worst[0], 'at_s': worst[1],
                           'series': [round(v, 2) for v in luma]},
            'sun_casters': {'reports': len(values), 'min': min(values), 'max': max(values),
                            'max_drop_fraction': worst_drop[0], 'at_s': worst_drop[1],
                            'series': values}}


def analyse(args):
    """Measure every captured take and write record.json beside the evidence."""
    record = {'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
              'floor_rect': FLOOR, 'solar_hours': SOLAR_HOURS, 'targets': {}}
    for target in TARGETS:
        for arm in ('before', 'after'):
            fixed, moving = {}, {}
            for pose in POSES:
                source = take_dir(args.output, arm, target, f'fixed-{pose}')
                if not (source / 'manifest.json').exists():
                    continue
                frames = frames_of(source, target)
                runtime = read(source / 'runtime.json')
                fixed[pose] = {'floor_luma': floor_luma(source, target, frames[-1:])[0],
                               'sun_casters': runtime['vegetation']['draws']['sun_casters'],
                               'draws': runtime['vegetation']['draws'],
                               'identity': read(source / 'wp21-identity.json')}
            for route in ROUTES:
                source = take_dir(args.output, arm, target, route)
                if (source / 'manifest.json').exists():
                    moving[route] = realtime_metrics(source, target) | {'identity': read(source / 'wp21-identity.json')}
            if fixed or moving:
                record['targets'].setdefault(target, {})[arm] = {'fixed': fixed, 'realtime': moving}
            if 'base' in fixed:
                base = fixed['base']
                for pose, row in fixed.items():
                    row['floor_delta'] = row['floor_luma'] - base['floor_luma']
                    row['caster_delta'] = row['sun_casters'] - base['sun_casters']
            for pose, row in fixed.items():
                print(f"{target:13} {arm:6} {pose:7} floor {row['floor_luma']:6.2f} "
                      f"({row.get('floor_delta', 0):+5.2f}) casters {row['sun_casters']} ({row.get('caster_delta', 0):+d})")
            for route, row in moving.items():
                f, c = row['floor_luma'], row['sun_casters']
                print(f"{target:13} {arm:6} {route:7} {row['frames']} frames, floor step max {f['max_frame_step']:.2f} "
                      f"at {f['at_s']:.2f}s, casters {c['min']}..{c['max']}, drop max {c['max_drop_fraction']:.3f} at {c['at_s']:.2f}s")
    args.evidence.mkdir(parents=True, exist_ok=True)
    write(args.evidence / 'record.json', record)


def retain(args):
    """Copy fixed frames, movies, contact strips and receipts into the evidence folder."""
    sys.path.insert(0, str(ROOT / 'scripts'))
    import prove_vegetation_stand
    prove_vegetation_stand.landmarks = lambda records, key, units: {}
    evidence = args.evidence.resolve()
    for target in TARGETS:
        for arm in ('before', 'after'):
            folder = evidence / target / arm
            for take in [f'fixed-{pose}' for pose in POSES] + list(ROUTES):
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
                        with gzip.open(source / rec['file']) as image:
                            prove_vegetation_stand.to_png(image.read(), png)
                elif target == 'mac-metal':
                    shutil.copyfile(source / 'preview-1x.mp4', folder / f'{take}.mp4')
                else:
                    prove_vegetation_stand.web_movie(folder, take, source, [r for _, _, r in frames])
                write(folder / f'{take}-receipt.json', {
                    'take': take, 'arm': arm, 'target': target, 'source_revision': manifest.get('source_revision'),
                    'complete': manifest.get('complete'), 'records': len(frames),
                    'identity': read(source / 'wp21-identity.json')})
            if (folder / 'fixed-base.png').exists():
                inputs = [folder / f'fixed-{pose}.png' for pose in POSES if (folder / f'fixed-{pose}.png').exists()]
                cmd = ['ffmpeg', '-y', '-v', 'error']
                for path in inputs:
                    cmd += ['-i', str(path)]
                labels = ''.join(f'[{i}]scale=640:-1[s{i}];' for i in range(len(inputs)))
                cols = 2 if len(inputs) > 1 else 1
                layout = '|'.join(f'{(i % cols) * 640}_{(i // cols) * 360}' for i in range(len(inputs)))
                stack = ''.join(f'[s{i}]' for i in range(len(inputs)))
                graph = labels + (f'{stack}xstack=inputs={len(inputs)}:layout={layout}' if len(inputs) > 1 else '[s0]null')
                subprocess.run(cmd + ['-filter_complex', graph, str(folder / 'fixed-poses.png')], check=True)
            print(folder)


def arm_cost(path, target, whole=False):
    """Capture-off medians over the last 120 timed frames, or every timed frame of a route.

    The per-pass GPU timers of one frame overlap, so their sum is not a duration: the Sun figure is
    the largest Sun-pass reading of each frame, which bounds the shadow work's span.
    """
    manifest, runtime = read(path / 'manifest.json'), read(path / 'runtime.json')
    if target == 'mac-metal':
        if not manifest.get('observer_only') or manifest.get('failure') or not runtime['complete']:
            raise SystemExit(f'{path}: incomplete capture-off take')
        frames = [(s['timed_pass_span_ns'], dict(s['gpu_pass_ns']), s.get('render_cpu_ns')) for s in runtime['gpu']
                  if s['timed_pass_span_ns'] and s['gpu_pass_ns']]
        load = [manifest['system_load'][f'{k}_load_1_5_15'][0] for k in ('before', 'after')]
    else:
        frames = [(s['frame_gpu_ns'], dict(s['pass_gpu_ns']), None) for s in runtime['cost']['frames']
                  if s['frame_gpu_ns']]
        load = [manifest[f'load_{k}'][0] for k in ('before', 'after')]
    if not whole:
        frames = frames[-120:]
    if len(frames) < 24:
        raise SystemExit(f'{path}: only {len(frames)} timed frames')
    median = lambda xs: sorted(xs)[len(xs) // 2]
    sun = [max((v or 0) for k, v in passes.items() if k.startswith('synthetic Sun')) for _, passes, _ in frames]
    cpu = [c for _, _, c in frames if c]
    return {'frames': len(frames), 'frame_ms': median([f for f, _, _ in frames]) / 1e6,
            'sun_span_ms': median(sun) / 1e6, 'cpu_render_ms': median(cpu) / 1e6 if cpu else None,
            'load_1m': load, 'revision': manifest.get('source_revision'),
            'identity': read(path / 'wp21-identity.json')}


def cost(args):
    """Capture-off before and after takes per target; fail only on a collapse over the look-around.

    `cost-look` turns the stationary eye through the whole look route, so it weighs every facing.
    `cost` holds the base pose, where the pre-WP21 selection drops every plant behind the camera
    plane from Sun casting; it is recorded as a diagnostic, not a tripwire arm.
    """
    result = {'rule': 'tripwire: after median <= 1.5 x before + 1 ms on the capture-off look-around, per target: '
                      'whole-frame GPU span and CPU render on Mac (its pass intervals overlap), whole-frame '
                      'GPU and the largest Sun-pass reading on Chrome',
              'targets': {}, 'base_hold': {}, 'failures': []}
    for target in TARGETS:
        pair = {arm: arm_cost(take_dir(args.output, arm, target, 'cost-look'), target, whole=True)
                for arm in ('before', 'after')}
        # Apple GPU pass intervals overlap (docs/CAPTURE.md), so a Sun-pass reading there also
        # stretches with other passes; on Mac the whole-frame span carries the Sun work.
        keys = ('frame_ms', 'cpu_render_ms') if target == 'mac-metal' else ('frame_ms', 'sun_span_ms')
        for key in keys:
            before, after = pair['before'][key], pair['after'][key]
            if before is not None and after > 1.5 * before + 1.0:
                result['failures'].append(f'{target} {key}: {before:.2f} -> {after:.2f} ms')
        result['targets'][target] = pair
        hold = {arm: arm_cost(take_dir(args.output, arm, target, 'cost'), target) for arm in ('before', 'after')
                if (take_dir(args.output, arm, target, 'cost') / 'manifest.json').exists()}
        result['base_hold'][target] = hold
        for name, arms in (('look', pair), ('base hold', hold)):
            print(target, name, {arm: (round(v['frame_ms'], 2), round(v['sun_span_ms'], 2),
                                       v['cpu_render_ms'] and round(v['cpu_render_ms'], 2), v['load_1m'])
                                 for arm, v in arms.items()})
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
    parser.add_argument('--store', type=Path)
    parser.add_argument('--builds', type=Path, default=Path('tmp/wp21'))
    parser.add_argument('--evidence', type=Path, default=Path('.orchestrate/evidence/VEGETATION/WP21'))
    opts = parser.parse_args()
    {'capture': capture, 'analyse': analyse, 'retain': retain, 'cost': cost}[opts.action](opts)
