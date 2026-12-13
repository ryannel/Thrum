"""Collect the six capture-off V1 frame cost rows on one Mac."""

import background_launch

import argparse
from collections import Counter
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys
import threading
import time
from uuid import uuid4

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
# A route whose clock advances across a long hole has not sampled the intervening views.
# Allow native scheduling tails up to one second and browser rAF gaps up to half a second.
ROUTE_GAP_LIMITS = {'mac-apple': (1_000, 60), 'mac-portable': (1_000, 60), 'chrome': (500, 30)}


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


def power_profile():
    source = command_text(['/usr/bin/pmset', '-g', 'ps']).splitlines()[0]
    settings = command_text(['/usr/bin/pmset', '-g', 'live'])
    mode = next(line.split()[1] for line in settings.splitlines() if line.split()[:1] == ['powermode'])
    return [source, mode]


def sample_load(stop, path):
    """Identify concurrent builds and timed Metal or Chrome jobs throughout each take."""
    with path.open('w') as stream:
        while not stop.is_set():
            snapshot = command_text(['/bin/ps', '-axro', 'pid,ppid,pcpu,comm'])
            rows = snapshot.splitlines()[1:]
            interesting = ('cargo', 'rustc', 'clang', 'sccache', 'Chrome', 'v1-game', 'workspace-tests',
                           'agent_loop', 'xtask', 'thrum-render', 'water-scene', 'Metal')
            tasks = [row for row in rows if any(name in row for name in interesting) or
                     ('/target/' in row and ('/deps/' in row or '/out/' in row))]
            stream.write(json.dumps({'at': utc(), 'load': os.getloadavg(),
                                     'leaders': rows[:12], 'builds_and_device_jobs': tasks[:80]}) + '\n')
            stop.wait(1)


def iostat_idle_samples(lines):
    """Yield one idle value per interval, omitting headers and the since-boot row."""
    measurements = (fields for line in lines if len(fields := line.split()) >= 6
                    and all(value.isdigit() for value in fields[-6:-3]))
    next(measurements, None)
    return (int(fields[-4]) for fields in measurements)


def paired_host_samples(folder):
    """Keep the one-second idle and unrelated build/device activity seen by a take."""
    host = json.loads((folder / 'host-load.json').read_text())
    launch = json.loads((folder / 'launch.json').read_text())
    scope = launch.get('host_sample_scope', 'whole take')
    start = end = None
    if scope == 'authored Chrome route':
        manifest = json.loads((folder / 'browser/manifest.json').read_text())
        runtime = json.loads((folder / 'browser/runtime.json').read_text())
        first, last = launch['requested_ticks']
        clock = manifest.get('page_time_origin_ms')
        raf = [row['raf_ms'] for row in runtime['opportunities'] if first <= row['tick'] <= last]
        if not isinstance(clock, (int, float)) or not raf:
            raise ValueError(f'{folder.name}: no browser clock for the host-load window')
        start, end = ((clock + bound) / 1000 for bound in (raf[0], raf[-1]))
    observed_start = datetime.fromisoformat(host['start']).timestamp()
    measurements = iostat_idle_samples((folder / 'system-iostat.txt').read_text().splitlines())
    idle = [value for index, value in enumerate(measurements)
            if start is None or start <= observed_start + index + 0.5 <= end]
    jobs = []
    native = launch['command'][0] if launch['row'] != 'chrome' else None
    process_rows = (folder / 'process-load.jsonl').read_text().splitlines()
    for line in process_rows:
        sample = json.loads(line)
        if start is not None and not start <= datetime.fromisoformat(sample['at']).timestamp() <= end:
            continue
        compiler = device = 0.0
        rows = {row.split(maxsplit=3)[0]: row.split(maxsplit=3)
                for row in sample['leaders'] + sample['builds_and_device_jobs']}
        for _, _, cpu, command in rows.values():
            path = Path(command)
            if path.name in ('rustc', 'clang', 'clang++', 'cc1', 'ld'):
                compiler += float(cpu)
            elif command != native and ('v1-game' == path.name or
                    ('/target/' in command and ('/deps/' in command or '/out/' in command))):
                device += float(cpu)
        jobs.append([round(compiler, 1), round(device, 1)])
    return {'idle': idle, 'jobs': jobs, 'process_samples': len(process_rows),
            'scope': scope, 'power_profiles': host['power_profiles']}


def verify_paired_host(left, right):
    """Reject a sustained load change while allowing a shared loaded host."""
    if left['scope'] != right['scope']:
        raise ValueError('Host traces cover different portions of the paired takes')
    for take in (left, right):
        if (len(take['idle']) < 4 or len(take['jobs']) < 4 or
                not all(0 <= idle <= 100 for idle in take['idle']) or
                not all(len(row) == 2 and all(value >= 0 for value in row) for row in take['jobs'])):
            raise ValueError('Missing one-second host samples for a route comparison')
    power = left['power_profiles'] + right['power_profiles']
    if len(power) != 4 or any(profile != power[0] for profile in power):
        raise ValueError(f'Host power changed across the matched pair: {power}')
    idle_medians = [median(take['idle']) for take in (left, right)]
    lower_idle = [sorted(take['idle'])[len(take['idle']) // 4] for take in (left, right)]
    # The lower quartile catches a sustained busy portion even if the median was quiet.
    if abs(idle_medians[0] - idle_medians[1]) > 15 or abs(lower_idle[0] - lower_idle[1]) > 20:
        raise ValueError(f'Host idle drift: medians {idle_medians}, lower quartiles {lower_idle}')
    compiler_medians = [median(row[0] for row in take['jobs']) for take in (left, right)]
    if abs(compiler_medians[0] - compiler_medians[1]) > 150:
        raise ValueError(f'Host compiler drift: median CPU {compiler_medians}')
    for index, name, limit in ((0, 'compiler', 150), (1, 'other device/test', 75)):
        sustained = [max(min(rows[i][index] for i in range(start, start + 3))
                         for start in range(len(rows) - 2))
                     for rows in (left['jobs'], right['jobs'])]
        if abs(sustained[0] - sustained[1]) > limit:
            raise ValueError(f'Host {name} drift: sustained CPU {sustained}')


def verify_observer_host(left, right, *, comparison='observer arms'):
    """Require the same host conditions across takes of one build."""
    verify_paired_host(left['host_samples'], right['host_samples'])
    thermal = [take['meta'].get('thermal') for take in (left, right)]
    if thermal[0] != thermal[1]:
        raise ValueError(f'Host thermal drift across {comparison}: {thermal}')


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


def chrome_route_presents(runtime):
    callbacks = runtime['opportunities']
    return [row for prior, row in zip(callbacks, callbacks[1:]) if row['presented'] > prior['presented']]


def check_route_coverage(recipe, presents, first, last):
    gap_ms, gap_ticks = ROUTE_GAP_LIMITS[recipe]
    spans = [(left, right) for left, right in zip(presents, presents[1:])
             if left[1] < last and right[1] > first]
    if not spans or spans[0][0][1] > first or spans[-1][1][1] < last:
        raise ValueError(f'{recipe}: presents do not bracket the authored route')
    for (left_ms, left_tick), (right_ms, right_tick) in spans:
        if right_ms - left_ms > gap_ms or right_tick - left_tick > gap_ticks:
            raise ValueError(f'{recipe}: present gap {right_ms - left_ms:.1f} ms, ticks {left_tick}–{right_tick}')


def run_arm(session, name, recipe, scene, arm, stores, *, held=False, binary=None, web_root=None, build=None,
            pair_attempt=None, locks_held=False, cooker=None, capture_source=None, match_host=False):
    from apple_governor_proof import awake_display

    if recipe != 'chrome':
        background_launch.physical_panel('V1 native frame cost')
    if arm not in ('control', 'detailed', 'fixed'):
        raise ValueError(f'Unknown frame cost arm: {arm}')
    if arm == 'fixed' and (not web_root if recipe == 'chrome' else not binary):
        raise ValueError('Fixed profiling requires an explicit historical build with the fixed observer')
    row = showcase.exit_rows()[recipe]
    route = json.loads(ROUTES[scene].read_text())
    if held:
        pose = route['keys'][0]
        route = dict(route, keys=[dict(pose, tick=0), dict(pose, tick=240)],
                     cuts=[], checkpoints=[])
    web_root = web_root or showcase.WEB
    wasm = web_root / showcase.WASM.name
    output = session / name
    output.mkdir()
    route_file = output / 'route.json'
    showcase.write_json(route_file, dict(route, render_extent=OUTPUT))
    detailed = arm in ('detailed', 'fixed')
    end = route['origin_tick'] + route['keys'][-1]['tick']
    if recipe == 'chrome':
        command = ['node', 'scripts/capture_v1_browser.mjs', '--control', 'off',
                   '--frame-cost', arm, '--scene', 'day' if scene == 'valley' else 'exit',
                   '--route-file', str(route_file), '--web-root', str(web_root),
                   '--cook', str(cooker or showcase.COOK), '--assets-source', str(stores / scene / 'source'),
                   '--wasm-receipt', 'on', '--output', str(output / 'browser')]
        if capture_source:
            command.extend(('--capture-source', str(capture_source)))
        for key, value in row['select'].items():
            command.extend((f'--{key}', value))
        switches = None
    else:
        (output / 'display').mkdir()
        switches = background_launch.physical_panel(
            'V1 native frame cost', showcase.native_exit_environment(stores / scene / 'store', row))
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
        'artifact_sha256': showcase.sha256(wasm if recipe == 'chrome' else Path(command[0])),
        'held_pose': held, 'build': build,
        'pair_attempt': pair_attempt, 'locks_held': locks_held,
        'host_sample_scope': 'authored Chrome route' if match_host and recipe == 'chrome' else 'whole take',
        'authored_route_sha256': showcase.sha256(ROUTES[scene]),
        'selections': row['expect'], 'requested_ticks': [route['origin_tick'], end],
        'switches': {key: value for key, value in (switches or {}).items()
                     if key.startswith('THRUM_') and key != background_launch.panel_access.REFERENCE},
    })
    if not locks_held:
        command = showcase.locked_capture('chrome' if recipe == 'chrome' else 'gpu', command)
    with awake_display():
        load_run(output, command, switches)
    if recipe == 'chrome':
        manifest = json.loads((output / 'browser/manifest.json').read_text())
        if not manifest['observer_only'] or manifest['records'] or manifest['encoded_bytes']:
            raise ValueError(f'{name}: browser did not keep image capture off')
        if manifest['instantiated_wasm_sha256'] != showcase.sha256(wasm):
            raise ValueError(f'{name}: Chrome loaded a different Wasm')
        for child in (output / 'browser').iterdir():
            if child.is_dir():
                shutil.rmtree(child)  # The unneeded browser profile and cooked copy.
        if locks_held:
            presents = chrome_route_presents(json.loads((output / 'browser/runtime.json').read_text()))
            check_route_coverage(recipe, [(row['raf_ms'], row['tick']) for row in presents],
                                 route['origin_tick'], end)
    else:
        frames = read_flushed_rows(output / 'frames.jsonl')
        presentations = [frame for frame in frames if frame['presented']]
        observed = Counter(tuple(frame['output_extent']) for frame in presentations)
        if set(observed) != {tuple(OUTPUT)}:
            raise ValueError(f'{name}: unexpected Mac output extents {observed}')
        if not presentations[0]['world_tick'] < route['origin_tick'] < end < presentations[-1]['world_tick']:
            raise ValueError(f'{name}: Mac presents did not bracket the full route')
        if locks_held:
            check_route_coverage(recipe, [(row['present_media'] * 1000, row['world_tick']) for row in presentations],
                                 route['origin_tick'], end)
    if arm == 'fixed':
        check_fixed_receipt(output, recipe, route['origin_tick'], end)
    print(f'{utc()} {name} complete', flush=True)


def check_fixed_receipt(output, recipe, first, last):
    # These readers join detailed records to presented submissions on the route.
    from showcase_cost import chrome_inputs, mac_inputs

    meta, workload, samples, *_ = (chrome_inputs(output, first, last) if recipe == 'chrome'
                                  else mac_inputs(output, recipe, first, last))
    if (set(workload) != {((1158, 749), 2)} or not meta['shell_timing_requested'] or
            not meta['effective_scene_timing'] or meta['timing_batches'] <= 0 or
            not any(sample['gpu_span_ns'] is not None for sample in samples)):
        raise ValueError(f'{output.name}: the historical build did not submit timed frames at 1158 × 749, tier 2')


def run_pair(session, prefix, recipe, scene, arm, builds, stores, identity, *, held, locks_held,
             match_host=False, cooker=None, capture_sources=None, attempts=3):
    names = [f'{prefix}-{label}-{arm}' for label, _ in builds]
    route = json.loads(ROUTES[scene].read_text())
    first = route['origin_tick']
    last = first + (240 if held else route['keys'][-1]['tick'])
    for attempt in range(1, attempts + 1):
        pair_attempt = uuid4().hex
        try:
            for name, (label, folder) in zip(names, builds):
                power = power_profile() if match_host else None
                run_arm(session, name, recipe, scene, arm, stores, held=held, binary=folder / 'v1-game',
                        web_root=folder / 'web', build=label, pair_attempt=pair_attempt, locks_held=locks_held,
                        cooker=cooker, capture_source=(capture_sources or {}).get(label), match_host=match_host)
                if power is not None:
                    host_path = session / name / 'host-load.json'
                    host = json.loads(host_path.read_text())
                    showcase.write_json(host_path, host | {'power_profiles': [power, power_profile()]})
            if locks_held and recipe != 'chrome':
                thermal = [{row['governor']['platform_thermal']
                            for row in read_flushed_rows(session / name / 'frames.jsonl')
                            if first <= row['world_tick'] <= last} for name in names]
                if not thermal[0] or thermal[0] != thermal[1]:
                    raise ValueError(f'Mac thermal state differs across the matched pair: {thermal}')
            if match_host:
                verify_paired_host(*(paired_host_samples(session / name) for name in names))
            return
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired, ValueError) as error:
            for name in names:
                path = session / name
                if path.is_dir():
                    kept = session / f'{name}-interrupted-{attempt}'
                    path.rename(kept)
                    identity.setdefault('interrupted', []).append(
                        {'take': name, 'kept': kept.name, 'at': utc(), 'error': str(error)[-400:]})
            showcase.write_json(session / 'session.json', identity)
            print(f'{utc()} {prefix}-{arm} interrupted: {error}', flush=True)
            if attempt == attempts:
                raise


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


def stage_build(folder):
    """Copy the built release and proving Wasm aside as one arm of a paired trial."""
    found = showcase.identities(web=True, built=True)
    if found['dirty']:
        raise ValueError('Commit the source before staging a paired build')
    folder.mkdir(parents=True)
    shutil.copy2(showcase.GAME, folder / 'v1-game')
    shutil.copytree(showcase.WEB, folder / 'web')
    staged = {'v1_game_sha256': showcase.sha256(folder / 'v1-game'),
              'wasm_sha256': showcase.sha256(folder / 'web' / showcase.WASM.name)}
    if staged != {key: found[key] for key in staged}:
        raise ValueError('The staged copy differs from the build')
    found['shader_sha256'] = {str(path.relative_to(ROOT)): showcase.sha256(path)
                              for path in sorted((ROOT / 'crates').rglob('*.wgsl'))}
    found['shader_constants_sha256'] = showcase.sha256(ROOT / 'crates/thrum-render/src/shader_constants.rs')
    showcase.write_json(folder / 'artifacts.json', found)


def pair_identity(builds):
    identity = {'builds': {}, 'host_before': host_state(), 'rustc': command_text(['rustc', '-Vv']),
                'native_flags': ['--release', '--locked', '--offline', '--features', 'v1-game/creation-counters'],
                'web_flags': ['--release', '--locked', '--offline', '--features', 'proving'],
                'evaluator': command_text(['git', 'rev-parse', 'HEAD']),
                'input_sha256': {name: showcase.sha256(ROOT / name) for name in (
                    'Cargo.lock', 'scripts/showcase_cost_capture.py', 'scripts/showcase_cost.py',
                    'scripts/capture_v1_browser.mjs', 'examples/v1-game/web/capture.mjs')}}
    for label, folder in builds:
        found = json.loads((folder / 'artifacts.json').read_text())
        if (showcase.sha256(folder / 'v1-game') != found['v1_game_sha256'] or
                showcase.sha256(folder / 'web' / showcase.WASM.name) != found['wasm_sha256']):
            raise ValueError(f'{label}: staged artifacts changed since staging')
        identity['builds'][label] = found
    parent, candidate = (identity['builds'][label] for label in ('parent', 'candidate'))
    if parent['v1_game_sha256'] == candidate['v1_game_sha256'] or parent['wasm_sha256'] == candidate['wasm_sha256']:
        raise ValueError('The parent and candidate artifacts are identical')
    revisions = (parent['commit'], candidate['commit'])
    # A pinned historical source can be rebuilt from its retained source archive after Git prunes the commit.
    if all(subprocess.run(['git', 'cat-file', '-e', f'{rev}^{{commit}}'], cwd=ROOT,
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0 for rev in revisions):
        identity['source_diff'] = command_text([
            'git', 'diff', *revisions, '--stat', '--', 'crates', 'examples', 'Cargo.lock'
        ]).splitlines()
    return identity


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('name', help='new scratch session directory name')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--one', nargs=3, metavar=('ROW', 'ROUTE', 'ARM'), help='one smoke take')
    mode.add_argument('--fixed', action='store_true', help=argparse.SUPPRESS)
    mode.add_argument('--lookup-binary', type=Path, help=argparse.SUPPRESS)
    mode.add_argument('--stage-build', action='store_true', help='copy the current release aside as NAME')
    mode.add_argument('--pair', nargs=2, type=Path, metavar=('PARENT', 'CANDIDATE'),
                      help='alternating complete-route parent and candidate takes on all six rows')
    mode.add_argument('--fixed-pair', nargs=2, type=Path, metavar=('PARENT', 'CANDIDATE'),
                      help='alternating complete-route fixed-workload takes on the governed rows')
    mode.add_argument('--held-pair', nargs=2, type=Path, metavar=('PARENT', 'CANDIDATE'),
                      help='alternating held-view fixed-workload parent and candidate takes on both Mac rows')
    parser.add_argument('--capture-sources', nargs=2, type=Path, metavar=('PARENT', 'CANDIDATE'),
                        help='source page folders for a staged historical browser pair')
    parser.add_argument('--row', nargs=2, metavar=('RECIPE', 'ROUTE'),
                        help='retake one complete comparison row')
    parser.add_argument('--round', type=int, choices=(1, 2), help='retake only one pair order')
    parser.add_argument('--locks-held', action='store_true',
                        help='the caller holds the row’s exclusive device lock for the selected order')
    args = parser.parse_args()
    if (args.row and (tuple(args.row) not in ROWS or not (args.pair or args.fixed_pair)) or
            args.round and not args.row or args.fixed_pair and args.row and args.row[0] == 'mac-portable'):
        parser.error('retakes require a row admitted by the complete-route comparison')
    if args.locks_held and not (args.row and args.round):
        parser.error('caller-held locks cover one complete comparison row and order')
    if args.fixed or (args.one and args.one[-1] == 'fixed'):
        parser.error('Fixed profiling requires --fixed-pair or --held-pair with historical builds')
    if args.lookup_binary:
        parser.error('The held lookup comparison requires a historical checkout with the fixed observer')
    pair_paths = args.pair or args.fixed_pair or args.held_pair
    if args.capture_sources and not pair_paths:
        parser.error('Historical capture sources require a staged pair')
    os.chdir(ROOT)
    if args.stage_build:
        stage_build(SCRATCH / args.name)
        return
    requested_row = args.one or args.row
    if requested_row is None or requested_row[0] != 'chrome':
        try:
            background_launch.physical_panel('V1 native frame cost')
        except background_launch.DisplayDeferred as failure:
            print(f'deferred: {failure}', file=sys.stderr)
            raise SystemExit(75) from failure
    if pair_paths:
        pair = tuple(zip(('parent', 'candidate'), (path.resolve() for path in pair_paths)))
        capture_sources = dict(zip(('parent', 'candidate'), (path.resolve() for path in args.capture_sources or ())))
        stores = prepare()
        session = SCRATCH / args.name
        session.mkdir()
        print(session, flush=True)
        identity = pair_identity(pair)
        identity['mode'] = ('complete routes' if args.pair else
                            'held view, fixed workload' if args.held_pair else 'complete routes, fixed workload')
        showcase.write_json(session / 'session.json', identity)
        if args.pair:
            blocks = [(1, ROWS, (pair, ('detailed', 'control'))),
                      (2, list(reversed(ROWS)), (tuple(reversed(pair)), ('control', 'detailed')))]
        else:
            fixed_rows = [row for row in ROWS if row[0] != ('chrome' if args.held_pair else 'mac-portable')]
            blocks = [(1, fixed_rows, (pair, ('fixed',))),
                      (2, list(reversed(fixed_rows)), (tuple(reversed(pair)), ('fixed',)))]
        for round_number, order, (builds, arms) in blocks:
            if args.round and round_number != args.round:
                continue
            for recipe, scene in order:
                if args.row and [recipe, scene] != args.row:
                    continue
                for arm in arms:
                    run_pair(session, f'{round_number}-{recipe}-{scene}', recipe, scene, arm, builds, stores,
                             identity, held=bool(args.held_pair), locks_held=args.locks_held,
                             capture_sources=capture_sources)
        identity['host_after'] = host_state()
        showcase.write_json(session / 'session.json', identity)
        return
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
