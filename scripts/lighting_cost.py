#!/usr/bin/env python3
"""LIGHTING WP1: record and check what the screen-space bounce costs.

    python3 scripts/lighting_cost.py record mac-metal --valley STORE --exit STORE
    python3 scripts/lighting_cost.py check mac-metal|chrome-webgpu

`record` times the valley and the exit scene at 1280 x 720, capture off, with the request off
(no occlusion, no bounce), with screen-space occlusion alone and with `Screen`, in the order
off, occlusion, screen, screen, occlusion, off, with the machine's load beside each run. It
writes `.orchestrate/evidence/LIGHTING/WP1/cost-<target>.json`; the Chrome record has the same
shape. `check` reads that record and fails unless every scene has every arm with its named
passes, its timed span and its load, and every figure of the `Screen` arm more than a quarter
above the occlusion-only arm has an investigation. No figure decides the check.
"""
import argparse
import json
import math
import os
import platform
import statistics
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EVIDENCE = ROOT / '.orchestrate/evidence/LIGHTING/WP1'
TARGETS = ('mac-metal', 'chrome-webgpu')
SCENES = ('valley', 'exit')
ARMS = ('off', 'occlusion', 'screen')
ORDER = ('off', 'occlusion', 'screen', 'screen', 'occlusion', 'off')
GATHER = 'screen-space occlusion gather'
BOUNCE = 'screen-space bounce resolve'
FORWARD = 'synthetic forward opaque'
FRAME = 'timed span'
EXTENT = [1280, 720]
TRIP = 1.25
# The held poses: the valley's noon start and the exit scene beside its boulders at 16 h.
POSES = {
    'valley': {'params': 'examples/v1-game/params/showcase-noon.params.json', 'camera': {}},
    'exit': {'params': '.orchestrate/evidence/LIGHTING/WP1/routes/boulder-low.params.json',
             'camera': {'THRUM_CAMERA_X': '238.6', 'THRUM_CAMERA_Z': '-345', 'THRUM_CAMERA_HEIGHT': '83.2'}},
}
ARM_ENV = {
    'off': {'THRUM_AMBIENT_OCCLUSION': 'off', 'THRUM_GLOBAL_ILLUMINATION': 'off'},
    'occlusion': {'THRUM_GLOBAL_ILLUMINATION': 'off'},
    'screen': {'THRUM_GLOBAL_ILLUMINATION': 'screen:1'},
}


def record_path(target):
    return EVIDENCE / f'cost-{target}.json'


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, text=True).strip()


def summary(frames):
    """Medians in milliseconds over the resident frames."""
    resident = [frame for frame in frames if frame['resident']]
    if len(resident) < 32:
        raise ValueError(f'only {len(resident)} resident frames')
    result = {FRAME: statistics.median(frame['frame_gpu_ns'] for frame in resident) / 1e6}
    names = set().union(*(frame['pass_gpu_ns'] for frame in resident))
    for name in names:
        values = [frame['pass_gpu_ns'][name] for frame in resident if name in frame['pass_gpu_ns']]
        result[name] = statistics.median(values) / 1e6
    return result


def record(args):
    binary = ROOT / 'target/release/examples/lighting_cost'
    stores = {'valley': args.valley.resolve(), 'exit': args.exit.resolve()}
    out = {
        'target': 'mac-metal', 'commit': git('rev-parse', '--short', 'HEAD'),
        'dirty': bool(git('status', '--porcelain', '--untracked-files=no')),
        'host': platform.platform(), 'logical_cpus': os.cpu_count(), 'extent': EXTENT, 'capture': False,
        'harness': 'examples/v1-game/examples/lighting_cost.rs, Metal, offscreen presenter, '
                   'graph GPU timestamps; medians over 96 resident frames of one held pose',
        'load_class': 'shared builder load (other agents run alongside; the load average is beside each run)',
        'runs': [], 'investigations': {},
    }
    for scene in SCENES:
        pose = POSES[scene]
        for order, arm in enumerate(ORDER):
            env = dict(os.environ, THRUM_SCENE=scene, THRUM_ASSET_STORE=str(stores[scene]),
                       **pose['camera'], **ARM_ENV[arm])
            for key in ('THRUM_AMBIENT_OCCLUSION', 'THRUM_GLOBAL_ILLUMINATION'):
                if key not in ARM_ENV[arm]:
                    env.pop(key, None)
            load_before = os.getloadavg()
            row = subprocess.run([str(binary), str(ROOT / pose['params'])], cwd=ROOT, env=env, text=True,
                                 stdout=subprocess.PIPE, check=True, timeout=300)
            result = json.loads(row.stdout)
            frames = result.pop('frames')
            out['runs'].append({
                'scene': scene, 'arm': arm, 'order': order, **result,
                'load_before': list(load_before), 'load_after': list(os.getloadavg()),
                'medians_ms': summary(frames), 'frame_count': len(frames),
            })
            print(scene, arm, json.dumps(out['runs'][-1]['medians_ms']), flush=True)
    path = args.output or record_path('mac-metal')
    previous = json.loads(path.read_text()) if path.exists() else {}
    out['investigations'] = previous.get('investigations', {})
    path.write_text(json.dumps(out, indent=1) + '\n')
    print(path)


def arm_medians(runs, scene, arm):
    rows = [run['medians_ms'] for run in runs if run['scene'] == scene and run['arm'] == arm]
    names = set(rows[0])
    if any(set(row) != names for row in rows):
        raise ValueError(f'{scene}/{arm}: named passes differ between runs')
    return {name: statistics.median(row[name] for row in rows) for name in names}


def check(target):
    path = record_path(target)
    if not path.exists():
        raise ValueError(f'no record at {path.relative_to(ROOT)}')
    record = json.loads(path.read_text())
    if record.get('target') != target or record.get('extent') != EXTENT or record.get('capture') is not False:
        raise ValueError('record is not a capture-off 1280 x 720 record for this target')
    for key in ('commit', 'host', 'harness', 'load_class'):
        if not record.get(key):
            raise ValueError(f'record has no {key}')
    runs = record['runs']
    table, trips = {}, []
    for scene in SCENES:
        for arm in ARMS:
            rows = [run for run in runs if run['scene'] == scene and run['arm'] == arm]
            if len(rows) < 2:
                raise ValueError(f'{scene}/{arm}: needs two alternated runs, has {len(rows)}')
            for run in rows:
                load = run.get('load_before'), run.get('load_after')
                if not all(isinstance(v, list) and len(v) == 3 and all(math.isfinite(x) and x >= 0 for x in v)
                           for v in load):
                    raise ValueError(f'{scene}/{arm}: a run has no machine load beside it')
                medians = run['medians_ms']
                if not all(math.isfinite(v) and v >= 0 for v in medians.values()) or medians.get(FRAME, 0) <= 0:
                    raise ValueError(f'{scene}/{arm}: missing or invalid timings')
                if FORWARD not in medians:
                    raise ValueError(f'{scene}/{arm}: no forward pass timing')
                if (GATHER in medians) != (arm != 'off'):
                    raise ValueError(f'{scene}/{arm}: the gather pass is {"absent" if arm != "off" else "present"}')
                if (BOUNCE in medians) != (arm == 'screen'):
                    raise ValueError(f'{scene}/{arm}: the bounce resolve is {"absent" if arm == "screen" else "present"}')
        table[scene] = {arm: arm_medians(runs, scene, arm) for arm in ARMS}
        base, screen = table[scene]['occlusion'], table[scene]['screen']
        figures = {FRAME: (base[FRAME], screen[FRAME]), FORWARD: (base[FORWARD], screen[FORWARD]),
                   'gather and bounce resolve': (base[GATHER], screen[GATHER] + screen[BOUNCE])}
        for name, (before, after) in figures.items():
            if before > 0 and after > TRIP * before:
                trips.append(f'{scene}: {name}')
    missing = [trip for trip in trips if not record.get('investigations', {}).get(trip)]
    if missing:
        raise ValueError('a tripped figure has no investigation: ' + ', '.join(missing))
    print(json.dumps({'passed': True, 'target': target, 'commit': record['commit'], 'tripped': trips,
                      'medians_ms': {scene: {arm: {k: round(v, 4) for k, v in sorted(values.items())
                                                   if k in (FRAME, GATHER, BOUNCE, FORWARD)}
                                             for arm, values in arms.items()}
                                     for scene, arms in table.items()}}, indent=1))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('command', choices=['record', 'check'])
    parser.add_argument('target', choices=TARGETS)
    parser.add_argument('--valley', type=Path)
    parser.add_argument('--exit', type=Path)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    try:
        if args.command == 'record':
            if args.target != 'mac-metal' or not (args.valley and args.exit):
                parser.error('record runs on mac-metal with --valley and --exit cooked stores')
            record(args)
        else:
            check(args.target)
    except ValueError as error:
        print(f'lighting cost check failed: {error}', file=sys.stderr)
        sys.exit(1)


if __name__ == '__main__':
    main()
