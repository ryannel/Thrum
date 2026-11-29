"""Collect the six capture-off V1 frame cost rows on one Mac."""

import argparse
from collections import Counter
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time

import run_v1_showcase as showcase
from showcase_frames import read_flushed_rows
from t2_load import LoadRecord

ROOT = showcase.REPO
SCRATCH = ROOT / 'tmp/v1-frame-cost'
OUTPUT = [2316, 1497]
PANEL = [3456, 2234]
ROUTES = {'valley': showcase.MOVING_ROUTE, 'exit': showcase.EXIT_FLYTHROUGH}
ROWS = [(recipe, route) for recipe in ('mac-apple', 'mac-portable', 'chrome') for route in ROUTES]
CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'


def utc():
    return datetime.now(timezone.utc).isoformat()


def command_text(command):
    return subprocess.check_output(command, cwd=ROOT, text=True).strip()


def host_state():
    return {
        'at': utc(),
        'os': command_text(['/usr/bin/sw_vers']),
        'machine': command_text(['/usr/sbin/sysctl', '-n', 'hw.model']),
        'gpu_displays': json.loads(command_text(['/usr/sbin/system_profiler', 'SPDisplaysDataType', '-json'])),
        'power': command_text(['/usr/bin/pmset', '-g', 'ps']),
        'power_settings': command_text(['/usr/bin/pmset', '-g', 'live']),
        'thermal': command_text(['/usr/bin/pmset', '-g', 'therm']),
        'chrome': command_text([CHROME, '--version']),
    }


def sample_load(stop, path):
    """Identify concurrent builds and timed Metal or Chrome jobs throughout each take."""
    with path.open('w') as stream:
        while not stop.is_set():
            snapshot = command_text(['/bin/ps', '-axro', 'pid,ppid,pcpu,comm'])
            rows = snapshot.splitlines()[1:]
            interesting = ('cargo', 'rustc', 'sccache', 'Chrome', 'v1-game', 'workspace-tests',
                           'agent_loop', 'xtask', 'thrum-render', 'water-scene', 'Metal')
            tasks = [row for row in rows if any(name in row for name in interesting)]
            stream.write(json.dumps({'at': utc(), 'load': os.getloadavg(),
                                     'leaders': rows[:12], 'builds_and_device_jobs': tasks[:80]}) + '\n')
            stop.wait(1)


def load_run(output, command, switches=None):
    before = utc()
    stop = threading.Event()
    sampler = threading.Thread(target=sample_load, args=(stop, output / 'process-load.jsonl'))
    load = LoadRecord(output)
    sampler.start()
    try:
        with (output / 'launch.log').open('w') as log:
            subprocess.run(command, cwd=ROOT, env=switches, stdout=log,
                           stderr=subprocess.STDOUT, check=True, timeout=235)
    finally:
        stop.set()
        sampler.join(10)
        showcase.write_json(output / 'host-load.json', {'start': before, 'end': utc(), **load.finish()})


def prepare():
    stores = SCRATCH / 'stores'
    stores.mkdir(parents=True, exist_ok=True)
    for scene, path in ROUTES.items():
        route = json.loads(path.read_text())
        folder = stores / scene
        folder.mkdir(exist_ok=True)
        store = folder / 'store'
        if not store.is_dir():
            source = showcase.copy_source(folder, exit_assets=showcase.EXIT_SOURCE if scene == 'exit' else None)
            showcase.cook_exit(folder, source, route['cooked_root'])
        if showcase.store_root(store) != route['cooked_root']:
            raise ValueError(f'{scene}: prepared store has the wrong cooked root')
    return stores


def run_arm(session, name, recipe, scene, arm, stores, *, held=False, binary=None):
    from apple_governor_proof import awake_display

    row = showcase.exit_rows()[recipe]
    route = json.loads(ROUTES[scene].read_text())
    if held:
        pose = route['keys'][1]
        route = dict(route, keys=[dict(pose, tick=0), dict(pose, tick=240)],
                     cuts=[], checkpoints=[])
    output = session / name
    output.mkdir()
    route_file = output / 'route.json'
    showcase.write_json(route_file, dict(route, render_extent=OUTPUT))
    detailed = arm in ('detailed', 'fixed')
    end = route['origin_tick'] + route['keys'][-1]['tick']
    if recipe == 'chrome':
        command = ['node', 'scripts/capture_v1_browser.mjs', '--control', 'off',
                   '--frame-cost', arm, '--scene', 'day' if scene == 'valley' else 'exit',
                   '--route-file', str(route_file), '--web-root', str(showcase.WEB),
                   '--cook', str(showcase.COOK), '--assets-source', str(stores / scene / 'source'),
                   '--wasm-receipt', 'on', '--output', str(output / 'browser')]
        for key, value in row['select'].items():
            command.extend((f'--{key}', value))
        switches = None
    else:
        (output / 'display').mkdir()
        switches = showcase.native_exit_environment(stores / scene / 'store', row)
        switches.update(THRUM_SCENE=scene, THRUM_GOVERNOR_ROUTE=str(route_file),
                        THRUM_ROUTE_OVERLAY=route['overlay'], THRUM_GOVERNOR_RECORD=(
                            'observed' if detailed else 'cadence-only'),
                        THRUM_MAC_TRANSITION=str(output), THRUM_MAC_TRANSITION_ARM='fullscreen',
                        THRUM_MAC_EDR_PROOF=str(output / 'display'), THRUM_MAC_OUTPUT_SCALE='67',
                        THRUM_MAC_FRAME_RATE='120', THRUM_MAC_FINISH_AFTER_TICK=str(end + 30),
                        THRUM_V1_FRAMES='9000', THRUM_SHOWCASE_CONTENT_REPORT=str(output / 'drawn.json'))
        if detailed:
            switches['THRUM_REPORT'] = '1'
        if arm == 'fixed':
            switches['THRUM_FIXED_FRAME_COST'] = '1'
        if held:
            hour = route['start']['solar_hours']
            switches['THRUM_MAC_SOLAR_SWEEP'] = json.dumps([[route['origin_tick'], end], [hour, hour]])
        command = [str(binary or showcase.GAME)]
    showcase.write_json(output / 'launch.json', {
        'command': command, 'arm': arm, 'row': recipe, 'route': scene, 'at': utc(),
        'artifact_sha256': showcase.sha256(showcase.WASM if recipe == 'chrome' else Path(command[0])),
        'held_pose': held,
        'authored_route_sha256': showcase.sha256(ROUTES[scene]),
        'selections': row['expect'], 'requested_ticks': [route['origin_tick'], end],
        'switches': {key: value for key, value in (switches or {}).items() if key.startswith('THRUM_')},
    })
    command = showcase.locked_capture('chrome' if recipe == 'chrome' else 'gpu', command)
    with awake_display():
        load_run(output, command, switches)
    if recipe == 'chrome':
        manifest = json.loads((output / 'browser/manifest.json').read_text())
        if not manifest['observer_only'] or manifest['records'] or manifest['encoded_bytes']:
            raise ValueError(f'{name}: browser did not keep image capture off')
        if manifest['instantiated_wasm_sha256'] != showcase.sha256(showcase.WASM):
            raise ValueError(f'{name}: Chrome loaded a different Wasm')
        for child in (output / 'browser').iterdir():
            if child.is_dir():
                shutil.rmtree(child)  # The unneeded browser profile and cooked copy.
    else:
        frames = read_flushed_rows(output / 'frames.jsonl')
        presentations = [frame for frame in frames if frame['presented']]
        observed = Counter(tuple(frame['output_extent']) for frame in presentations)
        if set(observed) != {tuple(OUTPUT)}:
            raise ValueError(f'{name}: unexpected Mac output extents {observed}')
    print(f'{utc()} {name} complete', flush=True)


def session_identity():
    builds = showcase.identities(web=True, built=True)
    inputs = {}
    for path in sorted((ROOT / 'crates').rglob('*.wgsl')):
        inputs[str(path.relative_to(ROOT))] = showcase.sha256(path)
    for filename in ('Cargo.lock', 'scripts/showcase_cost_capture.py',
                     'scripts/capture_v1_browser.mjs', 'examples/v1-game/web/capture.mjs'):
        inputs[filename] = showcase.sha256(ROOT / filename)
    return {
        'source': builds, 'input_sha256': inputs,
        'rustc': command_text(['rustc', '-Vv']),
        'native_flags': ['--release', '--locked', '--offline', '--features', 'v1-game/creation-counters'],
        'web_flags': ['--release', '--locked', '--offline', '--features', 'proving'],
        'failed_sitting_release': 'b8df49131',
        'runtime_source_diff': command_text([
            'git', 'diff', 'b8df49131', 'HEAD', '--name-status', '--', 'crates', 'examples', 'Cargo.lock'
        ]).splitlines(),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('name', help='new scratch session directory name')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--one', nargs=3, metavar=('ROW', 'ROUTE', 'ARM'), help='one smoke take')
    mode.add_argument('--fixed', action='store_true', help='all rows at fixed half-scale and tier two')
    mode.add_argument('--lookup-binary', type=Path, help='paired held Mac takes with a lookup-only comparison build')
    args = parser.parse_args()
    os.chdir(ROOT)
    stores = prepare()
    session = SCRATCH / args.name
    session.mkdir()
    print(session, flush=True)
    if args.one:
        recipe, scene, arm = args.one
        run_arm(session, f'{recipe}-{scene}-{arm}', recipe, scene, arm, stores)
        return
    identity = session_identity()
    if identity['source']['dirty']:
        raise ValueError('Commit the release and evaluator inputs before the six-row sitting')
    identity['host_before'] = host_state()
    showcase.write_json(session / 'session.json', identity)
    if args.fixed:
        for recipe, scene in ROWS:
            run_arm(session, f'{recipe}-{scene}-fixed', recipe, scene, 'fixed', stores)
    elif args.lookup_binary:
        for scene in ROUTES:
            binaries = (('shipping', None), ('single-lookup', args.lookup_binary.resolve()))
            for round_number, pair in ((1, binaries), (2, reversed(binaries))):
                for label, binary in pair:
                    name = f'{round_number}-mac-apple-{scene}-held-{label}'
                    run_arm(session, name, 'mac-apple', scene, 'fixed', stores, held=True, binary=binary)
    else:
        for round_number, order, arms in (
                (1, ROWS, ('control', 'detailed')),
                (2, reversed(ROWS), ('detailed', 'control'))):
            for recipe, scene in order:
                for arm in arms:
                    run_arm(session, f'{round_number}-{recipe}-{scene}-{arm}', recipe, scene, arm, stores)
    identity['host_after'] = host_state()
    showcase.write_json(session / 'session.json', identity)


if __name__ == '__main__':
    main()
