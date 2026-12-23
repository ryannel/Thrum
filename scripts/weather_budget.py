#!/usr/bin/env python3
"""Measure capture-off weather at play speed. Use the same checkout for both targets."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
from statistics import median
import subprocess
import tempfile

from capture_weather import ROOT

PRESETS = ('low', 'medium', 'high', 'ultra')
# Use the same weather windows as the motion suite. Keep the second wind
# and a shower on screen for the complete measurement interval.
CASES = ('clear', 'winds.at900', 'closing.at20100')
ARMS = (('before', False), ('clouds', True), ('after', False))
MODES = ('cadence', 'passes')


def distribution(values):
    values = sorted(values)
    if not values:
        return None
    if not all(math.isfinite(v) and v >= 0 for v in values):
        raise ValueError('invalid time sample')
    return {'median': median(values), 'p95': values[math.ceil(0.95 * len(values)) - 1],
            'max': values[-1]}


def analyse(record, height=1440):
    """Align the scheduled requests, actual drive calls and completed jobs by submission."""
    start, stop = record['warmup_ms'], record['end_ms']
    if (record['capture'] or height not in (720, 1080, 1440)
            or record['extent'] != [height * 16 // 9, height] or stop <= start
            or record.get('passed') is False):
        raise ValueError('wrong recording conditions')
    native = record['clock'] == 'elapsed-120'
    if not native and record['clock'] != 'requestAnimationFrame':
        raise ValueError('unknown clock')
    frames = {row['submission']: row for row in record['frames']}
    if len(frames) != len(record['frames']):
        raise ValueError('repeated completion')
    calls, ids, presented = [], [], []
    last = -1
    first_slot, end_slot = (round(t * 0.12) for t in (start, stop))
    previous_slot = 0
    previous_time = -1
    for call in record['calls']:
        if not (last <= call['start_ms'] <= call['end_ms']):
            raise ValueError('non-monotone observation')
        last = call['end_ms']
        if native:
            # Index the elapsed clock by the scheduled slot so a late
            # warm-up request cannot appear as a negative host miss.
            slot = call['index']
            if slot <= previous_slot or call['skipped'] != slot - previous_slot - 1:
                raise ValueError('inconsistent native scheduling gap')
            previous_slot = slot
            if not first_slot <= slot < end_slot:
                continue
        else:
            elapsed = call['timestamp_ms']
            if elapsed <= previous_time:
                raise ValueError('non-monotone animation timestamp')
            previous_time = elapsed
            if not start <= elapsed < stop:
                continue
        calls.append(call)
        submission = call['submission']
        if submission is not None:
            if submission not in frames or (ids and submission != ids[-1] + 1):
                raise ValueError('missing completion or non-consecutive submission')
            ids.append(submission)
            if not call['dropped']:
                presented.append(call['end_ms'])
    if len(presented) < 2:
        raise ValueError('fewer than two usable submissions in the measurement interval')
    completed = [frames[i] for i in ids]
    if any(f['timing_requested'] != record['instrumented'] for f in completed):
        raise ValueError('unexpected state of the timing observer')
    gaps = [b - a for a, b in zip(presented, presented[1:])]
    # Show the edge gaps and the request interval too. In particular a
    # closing stall must affect the reported rate even with no later frame.
    duration = max(stop, last) - start
    expected = end_slot - first_slot if native else None
    edges = [max(0, presented[0] - start), max(0, start + duration - presented[-1])]
    spans = [f['whole_timed_gpu_ms'] for f in completed if f.get('whole_timed_gpu_ms') is not None]
    if spans and not record['instrumented']:
        raise ValueError('unexpected timestamps in cadence run')
    passes = {}
    for frame in completed:
        for name, value in frame.get('passes_ms', []):
            passes.setdefault(name, []).append(value)
    sizes = [int(value) for value in re.findall(
        r'unique textures/nominal bytes=\(\d+, (\d+)\)', record['storage'])]
    if not sizes:
        raise ValueError('missing frame target storage')
    resources = record.get('cloud_resources')
    return {
        'clock': record['clock'], 'extent': record['extent'], 'measured_ms': duration, 'requests': len(calls),
        'host_misses': expected - len(calls) if native else None,
        'missed_views': len(calls) - len(presented), 'submitted': len(ids),
        'visible_submissions': len(presented), 'submitted_hz': 1000 * len(presented) / duration,
        'request_gap_ms': distribution([b['start_ms'] - a['start_ms'] for a, b in zip(calls, calls[1:])]),
        'gap_ms': distribution(gaps), 'gaps_over_30hz': sum(g > 1000 / 30 for g in gaps),
        'edges_ms': edges, 'edges_over_30hz': sum(g > 1000 / 30 for g in edges),
        'drive_ms': distribution(c['end_ms'] - c['start_ms'] for c in calls),
        'render_cpu_ms': distribution(f['render_cpu_ms'] for f in completed),
        'tick_cpu_ms': distribution(f['tick_cpu_ms'] for f in completed),
        'render_extents': sorted({tuple(f['render_extent']) for f in completed}),
        'reconstruction': record['reconstruction'], 'target_bytes': sum(sizes),
        'cloud_bytes': None if resources is None else sum(b for _, b in resources),
        'trace': record.get('trace'), 'water': record.get('quality'), 'gpu_span_ms': distribution(spans),
        'missing_timings': len(ids) - len(spans) if record['instrumented'] else None,
        'timed_frames': len(spans), 'timing_faults': sum(f['timing_fault'] for f in completed),
        'passes_ms': {key: distribution(values) for key, values in passes.items()},
        'ticks': [completed[0]['tick'], completed[-1]['tick']],
    }


def revision():
    def git(*args):
        return subprocess.check_output(['git', *args], cwd=ROOT)
    return {'commit': git('rev-parse', 'HEAD').decode().strip(),
            'dirty': bool(git('status', '--porcelain')),
            'diff_sha256': hashlib.sha256(git('diff', 'HEAD')).hexdigest()}


def measure(folder, target, settings, seconds, scale, recipe, height=1440):
    mode, passage, preset, arm = settings
    destination = folder / target / mode / passage / preset
    destination.mkdir(parents=True, exist_ok=True)
    file = destination / (arm + '.json')
    enabled = dict(ARMS)[arm]
    identity = {**revision(), 'passage': passage, 'preset': preset, 'mode': mode,
                'target': target, 'arm': arm, 'seconds': seconds, 'scale': scale, 'recipe': recipe}
    if height != 1440:
        identity['output_height'] = height
    if file.exists():
        saved = json.loads(file.read_text())
        if saved['identity'] != identity:
            raise ValueError(f'wrong revision or settings in {file}')
        raw = saved['record']
    else:
        with tempfile.TemporaryDirectory(dir=destination) as tmp:
            env = {k: v for k, v in os.environ.items()
                   if not k.startswith(('THRUM_WATER_', 'THRUM_WEATHER_')) and k != 'THRUM_RECIPE'}
            env.update(THRUM_WEATHER_PASSAGE=passage, THRUM_WATER_QUALITY=preset,
                       THRUM_WATER_CLOUD_CAPTURE=mode, THRUM_WEATHER_SECONDS=str(seconds),
                       THRUM_WATER_OUTPUT=tmp, THRUM_WATER_COMMIT=identity['commit'], THRUM_REQUIRE_GPU='1')
            env['THRUM_WEATHER_HEIGHT'] = str(height)
            if scale != 100:
                env['THRUM_WATER_RENDER_SCALE'] = str(scale)
            if recipe != 'scene':
                env.update(THRUM_RECIPE=recipe, THRUM_WATER_PRESENTATION='recipe',
                           THRUM_WATER_RECIPE='native' if recipe == 'apple-tile' else 'portable')
            if not enabled:
                env['THRUM_WATER_CLOUD_CONTROL'] = '1'
            if target == 'metal':
                name = mode
                command = ['cargo', 'test', '--locked', '--offline', '--release', '-p', 'water-scene',
                           '--test', 'it', '--', '--exact', 'clouds_sea_gpu::capture_selected_water_weather']
            else:
                name = 'run'
                command = ['node', 'scripts/check_water_browser.mjs', '--case', 'passage']
            when = datetime.now(timezone.utc).isoformat()
            load = os.getloadavg()
            subprocess.run(command, cwd=ROOT, env=env, check=True)
            raw = json.loads((Path(tmp) / (name + '.json')).read_text())
            saved = {'identity': identity, 'record': raw, 'started': when, 'host': platform.platform(),
                     'device': subprocess.check_output(['sysctl', '-n', 'machdep.cpu.brand_string'],
                                                       text=True).strip(),
                     'load': [load, os.getloadavg()]}
            if revision() != {k: identity[k] for k in ('commit', 'dirty', 'diff_sha256')}:
                raise ValueError('checkout changed during measurement')
            file.write_text(json.dumps(saved, allow_nan=False, separators=(',', ':')) + '\n')
    if (raw['commit'] != identity['commit'] or raw['enabled'] != enabled
            or raw['instrumented'] != (mode == 'passes') or raw['end_ms'] - raw['warmup_ms'] != 1000 * seconds
            or raw['target'] != {'metal': 'mac-metal', 'chrome': 'chrome-webgpu'}[target]):
        raise ValueError(f'incorrect arm for {file}')
    if target == 'metal':
        if raw['launch_quality'] != preset or raw['mode'] != mode or raw['passage'] != passage:
            raise ValueError(f'wrong native preset or mode for {file}')
    elif raw['route'] != (f'?passage={passage}&quality={preset}'
                          + ('' if enabled else '&cloud-control=off') + '&measure=weather'):
        raise ValueError(f'wrong browser route for {file}')
    if raw['quality'] and raw['quality']['asked'] != preset:
        raise ValueError(f'wrong water quality request for {file}')
    trace = raw['trace']
    if (trace is not None) != enabled or enabled != bool(raw['cloud_resources']):
        raise ValueError(f'wrong weather contribution for {file}')
    if enabled and trace['front_quality'] != min(PRESETS.index(preset), 2):
        raise ValueError(f'wrong trace quality for {file}')
    row = analyse(raw, height)
    expected = tuple((n * scale + 50) // 100 for n in raw['extent'])
    if row['render_extents'] != [expected]:
        raise ValueError(f'wrong internal resolution for {file}')
    if row['reconstruction'] != ('MetalFx' if recipe == 'apple-tile' else 'Taau'):
        raise ValueError(f'unexpected reconstruction for {file}')
    return {**identity, 'load': saved['load'], **row}


def fixed_passage(name):
    """Allow stations and the two-launch crossing. The budget runner sets playback to 1×."""
    station, *flags = name.split('.')
    if not re.fullmatch('[a-z]+', station):
        return False
    if station == 'crossing' and 'pair' in flags:
        return len(flags) == 1 or (len(flags) == 2 and 'solar' in flags)
    seen = set()
    for flag in flags:
        token = re.fullmatch(r'(seed|at)[0-9]+', flag)
        kind = token[1] if token else flag
        if not (token or flag in ('across', 'damp', 'broken')) or kind in seen:
            return False
        seen.add(kind)
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target', required=True, choices=['metal', 'chrome'])
    parser.add_argument('--passage', action='append', help='station or crossing.pair at 1x, e.g. squall.at1270')
    parser.add_argument('--quality', action='append', choices=PRESETS)
    parser.add_argument('--mode', action='append', choices=MODES)
    parser.add_argument('--seconds', type=int, default=4, choices=range(1, 8))
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--height', type=int, default=1440, choices=(720, 1080, 1440),
                        help='output height in pixels at 16:9')
    parser.add_argument('--scale', type=int, default=100, choices=(100, 85, 75, 67, 50),
                        help='internal render scale as a percentage of the output dimensions')
    parser.add_argument('--recipe', default='scene', choices=('scene', 'portable', 'apple-tile'),
                        help='compare forced recipes on Metal with the ordinary scene path')
    options = parser.parse_args()
    if options.recipe != 'scene' and options.target != 'metal':
        parser.error('forced reconstruction recipes require Metal')
    for mode in options.mode or MODES:
        for case in options.passage or CASES:
            if not fixed_passage(case):
                parser.error('expected a station or crossing.pair with optional .solar')
            for preset in options.quality or PRESETS:
                for arm, _ in ARMS:
                    row = measure(options.output, options.target, (mode, case + '.rate1', preset, arm),
                                  options.seconds, options.scale, options.recipe, options.height)
                    print(json.dumps({k: v for k, v in row.items() if k != 'passes_ms'}), flush=True)


if __name__ == '__main__':
    main()
