#!/usr/bin/env python3
"""Showcase forwarding entry point and proving-ground helpers.

The V1 showcase game lives in the sibling `thrum-games` repository (`v1-game`). Showcase commands
(`mac`, `chrome`, `layout`, `check`, `check --exit`, `exit`, `motion`, `frames` without
`--check-cost`, and `culling --exit`) forward to `python3 scripts/game_gate.py v1-game ...`
with their arguments unchanged.

Engine proving-ground commands (`culling` without `--exit`, `moving`, `reconstruction`, and
`frames --check-cost`) run locally against `examples/v1-game`. Engine-side drivers (such as
`exact_baselines.py`, `compare_v1_pixels.py`, `apple_tile_m0.py`, `showcase_cost*.py`, and
`culling_cost.py`) import `store_root`, `read_png`, `read_ppm`, and related proving-ground
helpers from this module.
"""

import background_launch

import argparse
import base64
import game_gate
import hashlib
import http.server
import itertools
import json
import math
import os
import shutil
import shlex
import signal
import tempfile
import struct
import subprocess
import sys
import threading
import time
import traceback
import urllib.parse
import webbrowser
import zlib
from pathlib import Path


REPO = Path(__file__).resolve().parent.parent
PARAMS = REPO / 'examples/v1-game/params'
SOURCE = REPO / 'examples/v1-game/assets/showcase'
EXIT_SOURCE = SOURCE.with_name('exit')
RAIN_SOURCE = SOURCE.with_name('rain') / 'patch'
RUNS = REPO / 'tmp/g7-showcase/runs'
COOK = REPO / 'target/release/thrum-cook'
GAME = REPO / 'target/release/v1-game'
SHIPPING_WEB = REPO / 'target/v1-game-web'
WEB = REPO / 'target/v1-game-web-proving'
WASM = WEB / 'v1_game_bg.wasm'
CHECKER = REPO / 'scripts/check_v1_browser.mjs'
EXIT_FLYTHROUGH = REPO / 'examples/v1-game/routes/exit-flythrough.json'
EXIT_HELD = EXIT_FLYTHROUGH.with_name('exit-held.json')
M5_RUNS = REPO / 'tmp/showcase-m5'
TOOLCHAIN = 'stable'

# Route order. Each stop's frame on both targets comes from applying its preset: native capture with
# THRUM_CAPTURE_PARAMS, Chrome through the checker's route case. Values live only in the presets.
ROUTE = ['sunrise', 'noon', 'sunset-clear-sun', 'sunset-sun', 'twilight', 'night-upslope']
# The diagnostic scene is held at the presets of the five stops with a negative control.
DIAGNOSTIC_STOPS = [stop for stop in ROUTE if stop != 'sunset-clear-sun']
# Frame source version, part of the baseline identity: 1 took stops from the fixed captures and the checker's sky
# phases; 2 applies each preset on both targets.
FRAMES = 2
KEYS = {'world.paused', 'sky.solar_time', 'camera.yaw', 'camera.pitch'}

# Comparator version: 2 maps both extents onto the grid by exact area coverage (version 1 used integer cells,
# which misaligned cell edges between 1252 and 1280 pixel frames by up to a pixel).
COMPARATOR = 2
# Thresholds per statistic (median, p95, max of 32x18 cell mean absolute 8-bit RGB difference), fixed by the
# calibration rule max(1, 3 x worst valley-to-native), rounded up, on the first run of this comparator and source
# root that passes both controls. None means that calibration run. Changing them is a recorded decision.
# Comparator 2, source root 59f0484f (authored ground, 80e519ec): worst valley 0.027, 0.062, 0.161 -> the 1.0 floor.
# Recalibrated for source root 70d2baf8 (G7 M4 continuous ground, 512² tile): worst valley 0.027, 0.052, 0.148 ->
# the same 1.0 floor, thresholds unchanged (approved by Thrum Core, G7 NOTES "Root verdict on ground variant E").
# SHOWCASE M9 lookout rim and 6.32 h sunrise, root f34397a1: worst valley 0.027, 0.050, 0.125 -> the 1.0 floor.
# The source root the thresholds were calibrated on. Another root needs a reviewed recalibration, so a parity
# regression that arrives with a content change is not absorbed.
CONTROL_RATIO = 10.0

# The moving proof route (seam 8). The route file is the only source of its keys, phase and checkpoints.
MOVING_ROUTE = REPO / 'examples/v1-game/routes/moving-v1.json'
# Per-tick identity both targets must log bit for bit at every routed tick.
MOVING_IDENTITY = ['alpha_bits', 'rendered_solar_bits', 'committed_solar_bits', 'eye', 'yaw', 'pitch', 'epoch', 'submission']


class Failure(Exception):
    pass


def route():
    found = sorted(path.name for path in PARAMS.glob('showcase-*.params.json'))
    expected = sorted(f'showcase-{stop}.params.json' for stop in ROUTE)
    if found != expected:
        raise Failure(f'route presets {found} differ from the route {expected}')
    stops = {}
    for stop in ROUTE:
        values = json.loads((PARAMS / f'showcase-{stop}.params.json').read_text())
        if set(values) != KEYS or values['world.paused'] is not True:
            raise Failure(f'{stop}: a route preset holds exactly {sorted(KEYS)} with world.paused true')
        stops[stop] = values
    return stops


def web_presets(web_root=WEB):
    """The web root must ship each checked-in route preset byte for byte, so a stale build never shows an old stop."""
    for stop in ROUTE:
        built = web_root / f'showcase-{stop}.params.json'
        if not built.is_file() or sha256(built) != sha256(PARAMS / built.name):
            raise Failure(f'{built} is missing or differs from the checked-in preset; rebuild the web page')


def sha256(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as file:
        for block in iter(lambda: file.read(1 << 20), b''):
            digest.update(block)
    return digest.hexdigest()


def git(*args):
    return subprocess.run(['git', *args], cwd=REPO, capture_output=True, text=True, check=True).stdout.strip()


def new_run(command, parent=RUNS):
    parent.mkdir(parents=True, exist_ok=True)
    run = parent / f'{command}-{time.strftime("%Y%m%d-%H%M%S")}'
    run.mkdir()
    return run


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + '\n')


def build(run, web, *, proving=True, creation_counters=False):
    """Build release thrum-cook and v1-game, plus the selected web bundle if asked."""
    started = time.monotonic()
    with open(run / 'build.log', 'w') as log:
        native = ['rustup', 'run', TOOLCHAIN, 'cargo', 'build', '--release', '--locked',
                  '-p', 'thrum-cook', '-p', 'v1-game', '--bin', 'thrum-cook', '--bin', 'v1-game']
        if creation_counters:
            native.extend(('--features', 'v1-game/creation-counters'))
        steps = [native]
        if web:
            steps.append(['sh', 'examples/v1-game/web/build.sh', *(['--proving'] if proving else [])])
        for step in steps:
            if subprocess.run(step, cwd=REPO, stdout=log, stderr=subprocess.STDOUT).returncode:
                raise Failure(f'build failed: {" ".join(step)} (see {run / "build.log"})')
    return time.monotonic() - started


def identities(web, built, *, web_root=WEB):
    # Under --no-build the binaries may predate the commit; only a run that builds proves they match it.
    # The run's main revision is the commit's merge base with main; origin/main itself may move during a session.
    found = {'commit': git('rev-parse', 'HEAD'), 'main_base': git('merge-base', 'HEAD', 'origin/main'),
             'origin_main_at_run': git('rev-parse', 'origin/main'),
             'dirty': bool(git('status', '--porcelain')), 'built_by_this_run': built}
    for name, path in [('thrum_cook', COOK), ('v1_game', GAME)] + ([('wasm', web_root / WASM.name)] if web else []):
        if not path.exists():
            raise Failure(f'{path} is not built; run without --no-build')
        found[f'{name}_sha256'] = sha256(path)
    return found


def copy_source(run, origin=SOURCE, exit_assets=None, *, rain=None):
    source = run / 'source'
    shutil.copytree(origin, source)
    if exit_assets is not None:
        for name in ('terrain.gltf', 'terrain.bin'):
            shutil.copyfile(exit_assets / name, source / name)
        for asset in sorted(exit_assets.glob('exit-*.*')):
            if asset.suffix in ('.bin', '.gltf', '.png'):
                shutil.copyfile(asset, source / asset.name)
        if rain in ('shower', 'soaked', 'half-dry'):
            for mesh in sorted(RAIN_SOURCE.iterdir()):
                if mesh.suffix in ('.bin', '.gltf'):
                    shutil.copyfile(mesh, source / mesh.name)
    return source


def exit_rows(path=None):
    config_path = Path(path) if path is not None else game_gate.games_repository(REPO) / 'v1-game/params/showcase-exit.json'
    config = json.loads(config_path.read_text())
    rows = config.get('rows')
    if not isinstance(rows, dict) or set(rows) != {'mac-apple', 'mac-portable', 'chrome'}:
        raise Failure(f'{config_path} must declare mac-apple, mac-portable and chrome rows')
    for name, row in rows.items():
        if not isinstance(row.get('select'), dict) or not isinstance(row.get('expect'), dict):
            raise Failure(f'{config_path} row {name} must declare select and expect objects')
        if set(row['expect']) != {'recipe', 'culling', 'reconstruction', 'governor', 'display'}:
            raise Failure(f'{config_path} row {name} has incomplete expected selections')
    return rows


def native_exit_environment(store, row):
    variables = {'recipe': 'THRUM_RECIPE', 'reconstruction': 'THRUM_RECONSTRUCTION',
                 'display': 'THRUM_MAC_EDR', 'governor': 'THRUM_GOVERNOR', 'culling': 'THRUM_CULLING'}
    env = {key: value for key, value in os.environ.items() if not key.startswith('THRUM_')}
    env.update({key: os.environ[key] for key in ('THRUM_BACKGROUND', 'THRUM_DISPLAY', background_launch.VIRTUAL_ID)
                if key in os.environ})
    env.update(THRUM_ASSET_STORE=str(store), THRUM_SCENE='exit')
    env.update({variables[key]: value for key, value in row['select'].items()})
    return env


def store_root(store):
    """The generation-1 root of a cooked store, refusing any other generation."""
    head = (store / 'HEAD').read_bytes()
    if head[:8] != b'THRMHEAD' or struct.unpack('<Q', head[16:24])[0] != 1:
        raise Failure(f'the cooked store {store} is not at generation 1')
    return head[24:56].hex()


def read_png(path):
    data = Path(path).read_bytes()
    if data[:8] != b'\x89PNG\r\n\x1a\n':
        raise Failure(f'{path}: not a PNG')
    pos, idat = 8, []
    while pos < len(data):
        length, kind = struct.unpack('>I4s', data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + length]
        if kind == b'IHDR':
            width, height, depth, colour, _, _, interlace = struct.unpack('>IIBBBBB', body)
            if depth != 8 or colour not in (2, 6) or interlace:
                raise Failure(f'{path}: unsupported PNG layout')
            bpp = 3 if colour == 2 else 4
        elif kind == b'IDAT':
            idat.append(body)
        pos += 12 + length
    raw = zlib.decompress(b''.join(idat))
    stride = width * bpp
    out = bytearray(height * stride)
    previous = bytearray(stride)
    offset = 0
    for y in range(height):
        kind = raw[offset]
        line = bytearray(raw[offset + 1:offset + 1 + stride])
        offset += 1 + stride
        if kind == 1:
            for x in range(bpp, stride):
                line[x] = (line[x] + line[x - bpp]) & 255
        elif kind == 2:
            line = bytearray((a + b) & 255 for a, b in zip(line, previous))
        elif kind == 3:
            for x in range(stride):
                left = line[x - bpp] if x >= bpp else 0
                line[x] = (line[x] + (left + previous[x]) // 2) & 255
        elif kind == 4:
            for x in range(stride):
                a = line[x - bpp] if x >= bpp else 0
                b = previous[x]
                c = previous[x - bpp] if x >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        elif kind != 0:
            raise Failure(f'{path}: unknown PNG filter {kind} on row {y}')
        out[y * stride:(y + 1) * stride] = line
        previous = line
    return width, height, bpp, bytes(out)


def read_ppm(path):
    data = Path(path).read_bytes()
    fields, pos = [], 0
    while len(fields) < 4:
        while data[pos:pos + 1].isspace():
            pos += 1
        if data[pos:pos + 1] == b'#':
            pos = data.index(b'\n', pos)
            continue
        end = pos
        while not data[end:end + 1].isspace():
            end += 1
        fields.append(data[pos:end])
        pos = end
    width, height = int(fields[1]), int(fields[2])
    pixels = data[pos + 1:]
    if fields[0] != b'P6' or fields[3] != b'255' or len(pixels) != width * height * 3:
        raise Failure(f'{path}: not a complete 8-bit binary PPM')
    return width, height, 3, pixels


def coverage(length, cells):
    """Each pixel's (cell, weight) parts when `length` pixels are mapped onto `cells` equal cells.

    Weights are exact area fractions, so frames of different extents average over the same regions
    of the view. Integer cell assignment would move cell edges by up to a pixel between extents.
    """
    parts = []
    for p in range(length):
        start, end = p * cells / length, (p + 1) * cells / length
        first = int(start)
        if first + 1 < end and first + 1 < cells:
            parts.append(((first, first + 1 - start), (first + 1, end - first - 1)))
        else:
            parts.append(((min(first, cells - 1), end - start),))
    return parts


def grid(path, columns=32, rows=18, crop=None):
    width, height, bpp, pixels = read_ppm(path) if str(path).endswith('.ppm') else read_png(path)
    return pixel_grid(path, width, height, bpp, pixels, columns, rows, crop)


def pixel_grid(path, width, height, bpp, pixels, columns=32, rows=18, crop=None):
    if len(pixels) != width * height * bpp:
        raise Failure(f'{path}: pixel bytes differ from {width}x{height}x{bpp}')
    x0, y0, x1, y1 = crop or (0, 0, width, height)
    if not (0 <= x0 < x1 <= width and 0 <= y0 < y1 <= height):
        raise Failure(f'{path}: crop {crop} outside {width}x{height}')
    across, down = coverage(x1 - x0, columns), coverage(y1 - y0, rows)
    sums = [[0.0, 0.0, 0.0, 0.0] for _ in range(columns * rows)]
    for y in range(y1 - y0):
        # Sum each source row into per-column totals first, then spread those over the rows it covers.
        line = [[0.0, 0.0, 0.0, 0.0] for _ in range(columns)]
        base = (y + y0) * width * bpp
        for x in range(x1 - x0):
            o = base + (x + x0) * bpp
            r, g, b = pixels[o], pixels[o + 1], pixels[o + 2]
            for cell, weight in across[x]:
                total = line[cell]
                total[0] += r * weight
                total[1] += g * weight
                total[2] += b * weight
                total[3] += weight
        for row, weight in down[y]:
            for column, total in enumerate(line):
                cell = sums[row * columns + column]
                cell[0] += total[0] * weight
                cell[1] += total[1] * weight
                cell[2] += total[2] * weight
                cell[3] += total[3] * weight
    return [[s[0] / s[3], s[1] / s[3], s[2] / s[3]] for s in sums]


def cell_differences(a, b):
    return [sum(abs(p - q) for p, q in zip(x, y, strict=True)) / 3 for x, y in zip(a, b, strict=True)]


def difference_statistics(cells):
    cells = sorted(cells)
    return [cells[len(cells) // 2], cells[int(len(cells) * 0.95)], cells[-1]]


def difference(a, b):
    return difference_statistics(cell_differences(a, b))


def close(a, b, tolerance):
    return abs(float(a) - float(b)) <= tolerance


def bounded(command, log, seconds, **options):
    """Run one check step with a deadline, so a hung step fails the check instead of holding it."""
    try:
        return subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, timeout=seconds, **options).returncode
    except subprocess.TimeoutExpired:
        raise Failure(f'{Path(command[0]).name} exceeded {seconds} s') from None


def bounded_capture(resource, command, log, seconds, **options):
    if resource is None:
        return bounded(command, log, seconds, **options)
    # Put the watchdog *inside* the admission boundary. The caller's deadline
    # governs the capture, not time spent behind another user of the device.
    guarded = [sys.executable, str(Path(__file__).resolve()), '_capture-deadline',
               str(seconds), *map(str, command)]
    code = subprocess.run(locked_capture(resource, guarded), stdout=log,
                          stderr=subprocess.STDOUT, **options).returncode
    if code == 124:
        raise Failure(f'{Path(command[0]).name} exceeded {seconds} s under the {resource} lock (see {log.name})')
    return code


def capture_deadline(seconds, command):
    """Run after lock admission. Retire the capture group before releasing its slot."""
    stopped = False

    def stop(*_):
        nonlocal stopped
        stopped = True

    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, stop)
    with subprocess.Popen(command, start_new_session=True) as child:
        deadline = time.monotonic() + seconds
        while not stopped and (remaining := deadline - time.monotonic()) > 0:
            try:
                return child.wait(timeout=min(remaining, .1))
            except subprocess.TimeoutExpired:
                continue
        # Give launchers (including the owner of the detached Chrome process)
        # a chance to clean up before forcing the capture's own group down.
        for sig in (signal.SIGTERM, signal.SIGKILL):
            try:
                os.killpg(child.pid, sig)
            except ProcessLookupError:
                break
            if sig == signal.SIGTERM:
                try:
                    child.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    pass
        return 130 if stopped else 124


def locked_capture(resource, command):
    script = os.environ.get('ORCHESTRATE_SCRIPT')
    if not script:
        raise Failure('set ORCHESTRATE_SCRIPT to agent_loop.py for the capture resource locks')
    return [sys.executable, script, 'lock', resource, '--', *command]


def cook_exit(run, source, expected_root):
    store = run / 'store'
    with (run / 'cook.log').open('w') as log:
        if bounded([str(COOK), 'cook', str(source), str(store)], log, 120, cwd=REPO):
            raise Failure(f'exit cook failed (see {run / "cook.log"})')
    if store_root(store) != expected_root:
        raise Failure('exit cooked root differs from the route')
    return store


def moving_native(run, name, store, route_path=MOVING_ROUTE, refusal=None):
    env = dict(os.environ, THRUM_CAPTURE_SCENE=str(run / name), THRUM_ASSET_STORE=str(store), THRUM_SCENE='valley',
               THRUM_CAPTURE_ROUTE=str(route_path), THRUM_ROUTE_OVERLAY='proof')
    with open(run / f'{name}.log', 'w') as log:
        code = bounded([str(GAME)], log, 300, env=env)
    if refusal is not None:
        # A negative control: the native driver must refuse, for the named reason.
        text = (run / f'{name}.log').read_text()
        if not code or refusal not in text:
            raise Failure(f'native control {name} was not refused for "{refusal}" (exit {code}; see {run / f"{name}.log"})')
        return next(line for line in text.splitlines() if refusal in line)
    if code:
        raise Failure(f'native moving route refused or failed (exit {code}; see {run / f"{name}.log"})')
    lines = [json.loads(line) for line in (run / name / 'route.jsonl').read_text().splitlines()]
    samples = {}
    for line in lines[1:]:
        # The native log carries the committed solar hour on each sample; Chrome reports it per step.
        samples[line['tick']] = line
    return lines[0], samples


def record_waits(directory):
    record = json.loads((directory / 'moving-route.record.json').read_text())
    return {'waits': record['slot_waits'], 'max_ms': record['slot_wait_max_ms']}


def moving_chrome(run, name, source, wasm, last):
    with open(run / f'{name}.log', 'w') as log:
        code = bounded(['node', str(CHECKER), '--case', 'moving-route', '--cook', str(COOK), '--web-root', str(WEB),
                        '--assets-source', str(source), '--output', str(run / name)], log, 600, cwd=REPO)
    if code:
        raise Failure(f'checker --case moving-route failed (see {run / f"{name}.log"})')
    result = json.loads((run / name / 'run.json').read_text())['results'][0]
    if result['actualWasmSha256'] != wasm:
        raise Failure(f'{name}: Chrome loaded Wasm {result["actualWasmSha256"]}, not the build')
    record = json.loads((run / name / 'moving-route.record.json').read_text())
    steps = {step['tick']: step for step in record['steps']}
    samples = {}
    for tick, sample in record['samples'].items():
        tick = int(tick)
        # Ticks after the route's last key are drain steps that collected its last samples.
        if tick in steps and tick <= last:
            samples[tick] = dict(sample, committed_solar_bits=steps[tick]['committed_solar_bits'])
    return record['header'], samples, steps


def moving_controls(run, source, route_file, wasm, native, origin, last):
    """Negative controls: Chrome page refusals, a Chrome-only phase the comparator must reject, and bad route files."""
    controls = {}
    with open(run / 'chrome-controls.log', 'w') as log:
        code = bounded(['node', str(CHECKER), '--case', 'moving-route-controls', '--cook', str(COOK), '--web-root', str(WEB),
                        '--assets-source', str(source), '--output', str(run / 'chrome-controls')], log, 900, cwd=REPO)
    if code:
        raise Failure(f'checker --case moving-route-controls failed (see {run / "chrome-controls.log"})')
    for result in json.loads((run / 'chrome-controls' / 'run.json').read_text())['results']:
        if result['actualWasmSha256'] not in (wasm, None):
            raise Failure(f'{result["case"]}: Chrome loaded Wasm {result["actualWasmSha256"]}, not the build')
        controls[result['case']] = result['route'].get('error') or 'completed'
    # Phase 0.1 on Chrome only: the comparator must reject every routed tick's alpha.
    record = json.loads((run / 'chrome-controls' / 'moving-route-phi.record.json').read_text())
    rejected = sum(1 for tick in range(origin, last + 1)
                   if record['samples'].get(str(tick), {}).get('alpha_bits') != native[tick]['alpha_bits'])
    if record['header']['phase'] == route_file['phase'] or rejected != last - origin + 1:
        raise Failure(f'phase 0.1 control: header {record["header"]["phase"]}, {rejected} of {last - origin + 1} ticks rejected')
    controls['moving-route-phi'] = f'header phase {record["header"]["phase"]}; alpha rejected at {rejected} of {last - origin + 1} ticks'
    # The image side, reported per checkpoint: a 0.4-tick camera offset may sit below the cell metric where the
    # camera moves slowly, so only the alpha comparison is required to reject it.
    controls['moving-route-phi-images'] = {
        checkpoint['name']: difference(grid(run / 'chrome-controls/moving-route-phi-checkpoints' / f'{checkpoint["name"]}.png'),
                                       grid(run / 'native-1/checkpoints' / f'{checkpoint["name"]}.ppm'))
        for checkpoint in route_file['checkpoints']}
    # Bad route files on the native driver.
    for name, change, refusal in [
            ('native-generation', lambda r: r.update(cooked_generation=2), 'is not the route\'s 2'),
            ('native-frame-cap', lambda r: r['keys'][-1].update(tick=600), 'frame cap'),
            ('native-yaw-step', lambda r: r['keys'][1].update(yaw_degrees=200.0), 'yaw step over'),
    ]:
        bad = json.loads(MOVING_ROUTE.read_text())
        change(bad)
        path = run / f'{name}.json'
        write_json(path, bad)
        controls[name] = moving_native(run, name, run / 'store', path, refusal)
    return controls


def moving(args):
    os.environ.setdefault('THRUM_RECONSTRUCTION', 'taau')
    os.environ.setdefault('THRUM_RECIPE', 'portable')
    route_file = json.loads(MOVING_ROUTE.read_text())
    origin, last = route_file['origin_tick'], route_file['origin_tick'] + route_file['keys'][-1]['tick']
    names = [checkpoint['name'] for checkpoint in route_file['checkpoints']]
    run = new_run('moving')
    report = {'command': 'moving', 'route': str(MOVING_ROUTE.relative_to(REPO)), 'route_sha256': sha256(MOVING_ROUTE),
              'comparator': COMPARATOR, 'passed': False, 'failures': [],
              'labels': {'native': 'native submitted SDR output', 'chrome': 'Chrome presented canvas'}}
    report['build_seconds'] = None if args.no_build else build(run, web=True)
    report['builds'] = identities(web=True, built=not args.no_build)
    write_json(run / 'run.json', report)
    failures = report['failures']
    try:
        source = copy_source(run)
        with open(run / 'cook.log', 'w') as log:
            if bounded([str(COOK), 'cook', str(source), str(run / 'store')], log, 120):
                raise Failure('thrum-cook cook failed')
        root = report['generation_1_root'] = store_root(run / 'store')
        if root != route_file['cooked_root']:
            raise Failure(f'the cooked root {root} is not the route\'s {route_file["cooked_root"]}')
        targets = {}
        for name in ['native-1', 'native-2']:
            header, samples = moving_native(run, name, run / 'store')
            targets[name] = {'header': header, 'samples': samples,
                             'images': {n: run / name / 'checkpoints' / f'{n}.ppm' for n in names}}
        for name in ['chrome-1', 'chrome-2']:
            header, samples, steps = moving_chrome(run, name, source, report['builds']['wasm_sha256'], last)
            targets[name] = {'header': header, 'samples': samples,
                             'images': {n: run / name / 'moving-route-checkpoints' / f'{n}.png' for n in names},
                             'slot_waits': record_waits(run / name)}
            if not (run / name / 'store/cas' / root[:2] / root).is_file():
                failures.append(f'same cooked input: generation-1 root {root} is absent from the {name} store')
        report['chrome_slot_waits'] = {name: targets[name]['slot_waits'] for name in ['chrome-1', 'chrome-2']}
        report['controls'] = moving_controls(run, source, route_file, report['builds']['wasm_sha256'], targets['native-1']['samples'],
                                             origin, last)

        # Extent and phase identity.
        for name, target in targets.items():
            header = target['header']
            if header.get('reconstruction') != 'Taau' or (name.startswith('native') and header.get('recipe') != 'Ok(Portable)'):
                failures.append(f'{name}: expected prepared TAAU and forced portable recipe, got {header}')
            if header['render_extent'] != route_file['render_extent'] or header['phase'] != route_file['phase'] \
                    or header['origin_tick'] != origin:
                failures.append(f'{name} header differs from the route: {header}')
            ticks = sorted(target['samples'])
            if ticks != list(range(origin, last + 1)):
                failures.append(f'{name} routed ticks are not {origin}..{last}: {len(ticks)} logged')

        # Per-tick identity: every target against native-1, every field bit for bit.
        reference = targets['native-1']['samples']
        mismatches = report['identity_mismatches'] = {}
        for name, target in targets.items():
            for tick in range(origin, last + 1):
                got, want = target['samples'].get(tick), reference.get(tick)
                if got is None or want is None:
                    continue
                for key in MOVING_IDENTITY:
                    if got.get(key) != want.get(key):
                        mismatches.setdefault(name, []).append({'tick': tick, 'field': key, 'got': got.get(key), 'want': want.get(key)})
        for name, found in mismatches.items():
            failures.append(f'{name}: {len(found)} per-tick identity mismatches against native-1, first {found[0]}')
        report['identity'] = {'fields': MOVING_IDENTITY, 'ticks': last - origin + 1, 'targets': sorted(targets)}

        # Images: repeat runs per target, then Chrome against native under the 32x18 cell metric, labelled.
        images = report['checkpoints'] = {}
        for checkpoint in names:
            entry = images[checkpoint] = {}
            for name, target in targets.items():
                path = target['images'][checkpoint]
                entry[name] = {'file': str(path.relative_to(run)), 'sha256': sha256(path)}
            for kind in ['native', 'chrome']:
                entry[f'{kind}_repeat_identical'] = entry[f'{kind}-1']['sha256'] == entry[f'{kind}-2']['sha256']
                if not entry[f'{kind}_repeat_identical']:
                    entry[f'{kind}_repeat'] = difference(grid(targets[f'{kind}-1']['images'][checkpoint]),
                                                         grid(targets[f'{kind}-2']['images'][checkpoint]))
            entry['chrome_vs_native'] = difference(grid(targets['chrome-1']['images'][checkpoint]),
                                                   grid(targets['native-1']['images'][checkpoint]))
            if any(value > limit for value, limit in zip(entry['chrome_vs_native'], THRESHOLDS)):
                failures.append(f'checkpoint {checkpoint}: Chrome presented canvas vs native submitted SDR output '
                                f'{entry["chrome_vs_native"]} exceeds {THRESHOLDS}')
            for kind in ['native', 'chrome']:
                repeat = entry.get(f'{kind}_repeat')
                if repeat and any(value > limit for value, limit in zip(repeat, THRESHOLDS)):
                    failures.append(f'checkpoint {checkpoint}: {kind} repeat runs differ by {repeat}')
        report['scope'] = ('Moving proof route on the cooked valley: per-tick identity of the actual authored camera, phase and '
                           'solar hour on both targets, and checkpoint images under their actual labels. Chrome images are '
                           'compositor captures of the presented canvas, not the submitted pre-display image. No timing, '
                           'cadence or display claim.')
        report['passed'] = not failures
    except Failure as error:
        failures.append(str(error))
    finally:
        write_json(run / 'run.json', report)
    print(f'{"PASS" if report["passed"] else "FAIL"}: {run / "run.json"}')
    for failure in failures:
        print(f'  {failure}')
    if failures:
        raise SystemExit(1)


def require_drawn_exit_publication(observed, route, label):
    expected = {'cooked_root': route['cooked_root'], 'generation': route['cooked_generation']}
    if observed != expected or type(observed['generation']) is not int:
        raise Failure(f'{label}: drawn publication {observed}, expected {expected}')


def metal_exit_oracle(run, recipe, env, route, command):
    """Run complete fresh worlds in order, retaining one lossless Direct stream per recipe."""
    origin = route['origin_tick']
    ticks = list(range(origin, origin + route['keys'][-1]['tick'] + 1))
    expected_recipe = {'portable': 'Ok(Portable)', 'apple-tile': 'Ok(AppleTile)'}[recipe]
    output = run / recipe
    output.mkdir()
    arms = {}
    with tempfile.TemporaryDirectory(prefix='reference-', dir=output) as scratch:
        reference = Path(scratch) / 'direct.rgba'
        for name in ('Direct', 'Frustum', 'Occlusion', 'DirectControl'):
            arm = output / name
            log_path = output / f'{name}.log'
            arm_env = dict(env, THRUM_CULLING_EXIT_ARM=name, THRUM_CULLING_EXIT_REFERENCE=str(reference),
                           THRUM_CULLING_OUTPUT=str(arm))
            started = time.monotonic()
            with log_path.open('w') as log:
                if bounded(command, log, 1200, env=arm_env, cwd=REPO):
                    raise Failure(f'{recipe} {name} oracle failed: {log_path}')
            rows = [json.loads(line) for line in (arm / 'rows.jsonl').read_text().splitlines()]
            header, result = rows[0], rows[-1]
            if header['recipe'] != expected_recipe:
                raise Failure(f'{recipe} {name}: the Metal oracle ran {header["recipe"]}')
            samples = rows[1:-1]
            if (result.get('equal') is not True or result.get('frames') != len(ticks)
                    or result.get('compared') != (0 if name == 'Direct' else len(ticks))
                    or [row['tick'] for row in samples] != ticks
                    or any(row['mode'] != name for row in samples)):
                raise Failure(f'{recipe} {name}: incomplete submitted route')
            require_drawn_exit_publication(result.get('drawn'), route, f'{recipe} {name}')
            if result.get('publication_frames') != len(ticks):
                raise Failure(f'{recipe} {name}: incomplete draw-residency coverage')
            arms[name] = {'header': header, **result, 'elapsed_seconds': time.monotonic() - started}
            if name in ('Frustum', 'Occlusion'):
                if any((row['counts'] or {}).get('active') != 10_000 for row in samples):
                    raise Failure(f'{recipe} {name}: incomplete exit population')
                caster_passes = sum('synthetic Sun caster cull' in (row['pass_gpu_ns'] or {}) for row in samples)
                if caster_passes != len(ticks) or not any(result['hidden_ticks']):
                    raise Failure(f'{recipe} {name}: missing Sun-caster sample or no hidden work')
                arms[name]['sun_caster_cull_samples'] = caster_passes
    return {'compared': len(ticks), 'equal': True, 'differing_ticks': 0, 'arms': arms}


def culling(args):
    """Run the existing mode oracles with the selected moving route and cooked scene."""
    scene = 'exit' if args.exit else 'valley'
    route_path = EXIT_FLYTHROUGH if args.exit else MOVING_ROUTE
    route_file = json.loads(route_path.read_text())
    expected_frames = route_file['keys'][-1]['tick'] + 1
    expected_bytes = math.prod(route_file['render_extent']) * 4
    run = new_run(f'culling-{args.target}-{"exit" if args.exit else "meshes" if args.meshes else "cubes"}')
    report = {'command': 'culling', 'target': args.target, 'meshes': args.meshes,
              'scene': scene, 'commit': git('rev-parse', 'HEAD'), 'route_sha256': sha256(route_path),
              'route_publication': {'cooked_root': route_file['cooked_root'],
                                    'generation': route_file['cooked_generation']}, 'passed': False}
    print(run, flush=True)
    write_json(run / 'run.json', report)
    try:
        if not args.no_build:
            build(run, web=args.target == 'chrome-webgpu')
        report['builds'] = identities(web=args.target == 'chrome-webgpu', built=not args.no_build)
        source = copy_source(run, exit_assets=EXIT_SOURCE) if args.exit else SOURCE
        if args.target == 'mac-metal':
            with open(run / 'cook.log', 'w') as log:
                if bounded([str(COOK), 'cook', str(source), str(run / 'store')], log, 120):
                    raise Failure(f'{scene} cook failed')
            report['cooked_root'] = store_root(run / 'store')
            if report['cooked_root'] != route_file['cooked_root']:
                raise Failure(f'the cooked {scene} does not match the moving route root')
            test_build = run / 'test-build.log'
            with test_build.open('w') as log:
                command = ['cargo', 'test', '--locked', '--offline', '--release', '-p', 'v1-game',
                           '--test', 'valley_culling_gpu', '--no-run', '--message-format=json']
                if bounded(command, log, 1200, cwd=REPO):
                    raise Failure(f'valley test build failed: {test_build}')
            artifacts = (json.loads(line) for line in test_build.read_text().splitlines()
                         if line.startswith('{'))
            executable, = (REPO / row['executable'] for row in artifacts
                           if row['reason'] == 'compiler-artifact' and row.get('executable')
                           and row['target']['name'] == 'valley_culling_gpu'
                           and row['target']['kind'] == ['test'])
            report['oracle_binaries'] = {str(executable.relative_to(REPO)): sha256(executable)}
            report['recipes'] = {}
            command = [str(executable), '--ignored', '--nocapture']
            for recipe in ('portable', 'apple-tile'):
                output = run / recipe
                env = dict(os.environ, THRUM_SCENE=scene, THRUM_ASSET_STORE=str(run / 'store'),
                           THRUM_CAPTURE_ROUTE=str(route_path), THRUM_CULLING_OUTPUT=str(output),
                           THRUM_VALLEY_MESHES='on' if args.meshes else 'off', THRUM_RECIPE=recipe,
                           THRUM_CULLING_SOURCE='sdr')
                if args.exit:
                    report['recipes'][recipe] = metal_exit_oracle(run, recipe, env, route_file, command)
                    write_json(run / 'run.json', report)
                    continue
                with open(run / f'{recipe}.log', 'w') as log:
                    if bounded(command, log, 1200, env=env, cwd=REPO):
                        raise Failure(f'{recipe} oracle failed: {run / f"{recipe}.log"}')
                rows = [json.loads(line) for line in (output / 'rows.jsonl').read_text().splitlines()]
                if rows[-1].get('compared') != expected_frames or rows[-1].get('equal') is not True:
                    raise Failure(f'{recipe}: incomplete route')
                report['recipes'][recipe] = {'header': rows[0], **rows[-1]}
        else:
            report['modes'] = {}
            for mode in ('direct', 'default', 'frustum', 'occlusion'):
                output = run / mode
                env = dict(os.environ, THRUM_SCENE=scene, THRUM_ROUTE_CULLING=mode,
                           THRUM_VALLEY_MESHES='on' if args.meshes else 'off', THRUM_CULLING_PROOF='on')
                with open(run / f'{mode}.log', 'w') as log:
                    if bounded(['node', str(CHECKER), '--case', 'moving-route', '--cook', str(COOK),
                                '--web-root', str(WEB), '--assets-source', str(source),
                                '--output', str(output)], log, 600, env=env, cwd=REPO):
                        raise Failure(f'Chrome {mode} oracle failed: {run / f"{mode}.log"}')
                actual, = json.loads((output / 'run.json').read_text())['results']
                if actual['actualWasmSha256'] != report['builds']['wasm_sha256']:
                    raise Failure(f'Chrome {mode} ran a different Wasm build')
                record = json.loads((output / 'moving-route.record.json').read_text())
                direct_record = json.loads((run / 'direct/moving-route.record.json').read_text())
                resolved = 'Direct' if mode == 'direct' else 'Occlusion' if mode == 'occlusion' else 'Frustum'
                if f'culling={resolved}' not in record['header']['culling']:
                    raise Failure(f'Chrome {mode} did not resolve to {resolved}')
                report['modes'][mode] = {'resolved': resolved, 'header': record['header'],
                                         'actual_wasm_sha256': actual['actualWasmSha256'], 'checkpoints': []}
                if args.exit:
                    report['modes'][mode]['slot_wait_ms'] = {'limit': record['slot_wait_limit_ms'],
                                                            'max': record['slot_wait_max_ms']}
                    report['modes'][mode]['exit'] = record['exit']
                    if (record['exit']['row_generation'] != route_file['cooked_generation']
                            or (mode != 'direct' and record['exit']['active'] != 10_000)
                            or record['exit']['mover'] == record['checkpoints'][0]['mover']):
                        raise Failure(f'Chrome {mode} did not draw the populated exit with moving entities')
                for index, checkpoint in enumerate(route_file['checkpoints']):
                    name = checkpoint['name']
                    captured = record['checkpoints'][index]
                    oracle = direct_record['checkpoints'][index]
                    if args.exit:
                        require_drawn_exit_publication(captured.get('drawn'), route_file,
                                                       f'Chrome {mode} at {name}')
                        if index == 0:
                            report['modes'][mode]['drawn'] = captured['drawn']
                    if not captured.get('sha256') or captured['bytes'] != expected_bytes or captured['sha256'] != oracle.get('sha256'):
                        raise Failure(f'Chrome {mode} submitted bytes differ from Direct at {name}')
                    image = read_png(output / 'moving-route-checkpoints' / f'{name}.png')
                    direct = read_png(run / 'direct/moving-route-checkpoints' / f'{name}.png')
                    if image != direct:
                        raise Failure(f'Chrome {mode} differs from Direct at {name}')
                    report['modes'][mode]['checkpoints'].append(captured if args.exit else name)
                report['modes'][mode]['equal'] = True
        report['passed'] = True
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        write_json(run / 'run.json', report)
        print(f'{"PASS" if report["passed"] else "FAIL"}: {run / "run.json"}')


def reconstruction(args):
    """Independent held-state reference on the submitted portable game path."""
    from reconstruction_difference import compare, self_check
    from statistics import median
    self_check()
    run = new_run('reconstruction')
    report = {'command': 'reconstruction', 'target': args.target, 'extent': [640,360],
              'commit': git('rev-parse','HEAD'), 'passed': False, 'cut': args.cut,
              'metric': 'whole-frame submitted 8-bit SDR CIEDE2000, D65, nearest-rank p99',
              'tolerance': 3, 'checkpoints': {}, 'timing': {}, 'load_start': os.getloadavg(),
              'arm_order': ['reference','taau','off','broken'],
              'timing_scope': '640x360 held showcase checkpoints; paused world; capture on in both paired arms; first 16 frames excluded; registered GPU jobs serialized by caller; shared host load',
              'design_1080p_estimate_ms': [0.2,0.5]}
    try:
        if not args.no_build:
            build(run, web=False)
        with open(run/'cook.log','w') as log:
            if bounded([str(COOK),'cook',str(SOURCE),str(run/'store')],log,120):
                raise Failure('valley cook failed')
        report['cooked_root'] = store_root(run/'store')
        env = dict(os.environ, THRUM_SCENE='valley', THRUM_RECIPE='portable',
                   THRUM_ASSET_STORE=str(run/'store'), THRUM_RECONSTRUCTION_OUTPUT=str(run/'frames'))
        with open(run/'oracle.log','w') as log:
            if bounded(['cargo','test','--locked','--offline','--release','-p','v1-game','--lib',
                        'reconstruction_reference_on_submitted_game_frames','--','--ignored'],log,1800,
                       env=env,cwd=REPO/'examples/v1-game'):
                raise Failure(f'game reconstruction oracle failed: {run / "oracle.log"}')
        report['device'] = json.loads((run/'frames/build.json').read_text())
        executable = Path(report['device']['executable'])
        report['oracle_binaries'] = {str(executable.relative_to(REPO)):sha256(executable)}
        for name in ROUTE:
            directory = run/'frames'/name
            frames = [json.loads(line) for line in (directory/'frames.jsonl').read_text().splitlines()]
            held = {(row['state'],json.dumps(row['celestial']),tuple(row['exposure'][:4]),row['cooked_generation']) for row in frames}
            if len(held) != 1 or len(frames) != 4*64:
                raise Failure(f'{name}: reference and judged frames did not hold the same state')
            pair = report['timing'][name] = {}
            for mode in ('taau','off'):
                samples = [row['passes'] for row in frames if row['mode'] == mode and row['frame'] >= 16]
                if any(sample is None for sample in samples):
                    pair[mode] = {'available':False}
                    continue
                totals = [sum(p['ns'] for p in sample if p['name'] != 'V1 surface present') for sample in samples]
                resolve = [p['ns'] for sample in samples for p in sample if p['name'] == 'portable TAAU']
                pair[mode] = {'available':True,'frames':len(samples),'scene_p50_ns':median(totals),
                              'taau_passes':len(resolve),'taau_p50_ns':median(resolve) if resolve else None}
            if pair['taau'].get('taau_p50_ns') is not None:
                heuristic = pair['taau']['taau_p50_ns']*9/1e6
                pair['pixel_ratio_1080p_heuristic_ms'] = heuristic
                pair['tripwire_only_outside_estimate'] = not .2 <= heuristic <= .5
            def pixels(mode, frame=64):
                path = directory/f'{mode}-{frame}.ppm'
                raw = path.read_bytes()
                # The oracle writes a fixed three-line P6 header.
                header = f'P6\n640 360\n255\n'.encode()
                if not raw.startswith(header) or len(raw)-len(header) != 640*360*3:
                    raise Failure(f'invalid full-frame image: {path}')
                return raw[len(header):]
            reference = pixels('reference')
            linear_cycles = json.loads((directory/'linear-cycles.json').read_text())
            if not linear_cycles['within_float_rounding']:
                raise Failure(f'{name}: submitted linear cycle averages differ')
            row = report['checkpoints'][name] = {mode:compare(pixels(mode),reference) for mode in ('taau','off','broken')}
            row['linear_cycles'] = dict(linear_cycles, hashes={str(frame):sha256(directory/f'reference-linear-{frame}.f32le') for frame in (32,64)})
            row['reference_sdr_cycle_equal'] = pixels('reference',32) == reference
            row['pass'] = row['taau']['p99'] <= 3 and row['taau']['p99'] < row['off']['p99']
            row['broken_rejected'] = not (row['broken']['p99'] <= 3 and row['broken']['p99'] < row['off']['p99'])
        report['passed'] = all(row['pass'] and row['broken_rejected'] for row in report['checkpoints'].values())
        report['cut_comparison'] = json.loads((run/'frames/cut.json').read_text())
        report['passed'] &= report['cut_comparison']['cut_equals_reset'] and report['cut_comparison']['suppressed_differs']
        if not report['passed']:
            raise Failure('reconstruction tolerance or history-disabled negative control failed')
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        report['load_end'] = os.getloadavg()
        write_json(run/'run.json',report)
        print(f'{"PASS" if report["passed"] else "FAIL"}: {run / "run.json"}')


def forward_to_game_gate(argv):
    gate = REPO / 'scripts/game_gate.py'
    result = subprocess.run([sys.executable, str(gate), 'v1-game', *argv], cwd=REPO)
    raise SystemExit(result.returncode)


def should_forward(argv):
    if not argv:
        return False
    cmd = argv[0]
    rest = argv[1:]
    if cmd in ('mac', 'chrome', 'layout', 'check', 'exit', 'motion'):
        return True
    if cmd == 'frames' and '--check-cost' not in rest and not any(a.startswith('--check-cost=' ) for a in rest):
        return True
    if cmd == 'culling' and '--exit' in rest:
        return True
    return False


def exit_frames(args):
    if args.check_cost:
        import showcase_cost
        showcase_cost.check(args.check_cost, args.target)
        return
    forward_to_game_gate(sys.argv[1:])


def main():
    if should_forward(sys.argv[1:]):
        forward_to_game_gate(sys.argv[1:])
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    frames_command = commands.add_parser('frames', help='verify compact cost comparison or forward exit frames')
    frames_command.add_argument('--target', required=True, choices=['mac-metal', 'chrome-webgpu'])
    frames_command.add_argument('--check-cost', choices=['frame-headroom', 'integrated', 'baseline', 'first', 'repair', 'horizon-decision', 'residual', 'full-refresh-candidate'],
                                help='verify the retained compact cost comparison offline')
    for name in ('moving', 'culling', 'reconstruction'):
        command = commands.add_parser(name)
        command.add_argument('--no-build', action='store_true', help='use the existing release and web builds')
    commands.choices['culling'].add_argument('--target', required=True, choices=['mac-metal', 'chrome-webgpu'])
    commands.choices['culling'].add_argument('--meshes', action='store_true')
    commands.choices['culling'].add_argument('--exit', action='store_true')
    commands.choices['reconstruction'].add_argument('--target', required=True, choices=['mac-metal'])
    commands.choices['reconstruction'].add_argument('--cut', action='store_true')
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(KeyboardInterrupt))
    try:
        {'moving': moving, 'culling': culling, 'reconstruction': reconstruction, 'frames': exit_frames}[args.command](args)
    except (Failure, OSError, ValueError, KeyError, TypeError, StopIteration) as error:
        print(f'FAIL: {error}', file=sys.stderr)
        raise SystemExit(1)


if __name__ == '__main__':
    if sys.argv[1:2] == ['_capture-deadline']:
        raise SystemExit(capture_deadline(float(sys.argv[2]), sys.argv[3:]))
    main()
