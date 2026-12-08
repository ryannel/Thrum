#!/usr/bin/env python3
"""Forward V1 showcase commands to the game gate, and keep engine-side helpers.

The V1 showcase game lives in the sibling repository `/Users/ryannel/Workspace/thrum-games/v1-game`.
Running this script forwards game commands (`mac`, `chrome`, `layout`, `check`, `exit`, `frames`)
to `python3 scripts/game_gate.py v1-game ...` so recorded command lines keep working.

Engine-side drivers (such as `exact_baselines.py`, `compare_v1_pixels.py`, `apple_tile_m0.py`,
`showcase_cost*.py`, and `culling_cost.py`) import `store_root`, `read_png`, `read_ppm`, and
related proving-ground helpers from this module.
"""

import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import struct
import subprocess
import sys
import time
import zlib

import background_launch

REPO = Path(__file__).resolve().parent.parent
PARAMS = REPO / 'examples/v1-game/params'
SOURCE = REPO / 'examples/v1-game/assets/showcase'
EXIT_SOURCE = SOURCE.with_name('exit')
RAIN_SOURCE = SOURCE.with_name('rain') / 'patch'
RUNS = REPO / 'tmp/g7-showcase/runs'
COOK = REPO / 'target/release/thrum-cook'
GAME = REPO / 'target/release/v1-game'
WEB = REPO / 'target/v1-game-web-proving'
WASM = WEB / 'v1_game_bg.wasm'
MOVING_ROUTE = REPO / 'examples/v1-game/routes/moving-v1.json'
EXIT_FLYTHROUGH = REPO / 'examples/v1-game/routes/exit-flythrough.json'
ROUTE = ['sunrise', 'noon', 'sunset-clear-sun', 'sunset-sun', 'twilight', 'night-upslope']
KEYS = {'world.paused', 'sky.solar_time', 'camera.yaw', 'camera.pitch'}
MOVING_IDENTITY = ['alpha_bits', 'rendered_solar_bits', 'committed_solar_bits', 'eye', 'yaw', 'pitch', 'epoch', 'submission']

_FROZEN_EXIT_ROWS = {
    'mac-apple': {
        'select': {'recipe': 'apple-tile', 'reconstruction': 'metalfx', 'display': 'edr', 'governor': 'on', 'culling': 'occlusion'},
        'expect': {'recipe': 'AppleTile', 'reconstruction': 'MetalFx', 'display': 'Edr', 'governor': True, 'culling': 'Occlusion'},
    },
    'mac-portable': {
        'select': {'recipe': 'portable', 'reconstruction': 'taau', 'display': 'sdr', 'governor': 'off', 'culling': 'occlusion'},
        'expect': {'recipe': 'Portable', 'reconstruction': 'Taau', 'display': 'Sdr', 'governor': False, 'culling': 'Occlusion'},
    },
    'chrome': {
        'select': {'reconstruction': 'taau', 'governor': 'on', 'culling': 'frustum'},
        'expect': {'recipe': 'Portable', 'reconstruction': 'Taau', 'display': 'Sdr', 'governor': True, 'culling': 'Frustum'},
    },
}


class Failure(Exception):
    pass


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


def route():
    stops = {}
    for stop in ROUTE:
        values = json.loads((PARAMS / f'showcase-{stop}.params.json').read_text())
        if set(values) != KEYS or values['world.paused'] is not True:
            raise Failure(f'{stop}: a route preset holds exactly {sorted(KEYS)} with world.paused true')
        stops[stop] = values
    return stops


def exit_rows(path=None):
    if path is not None:
        return json.loads(Path(path).read_text())['rows']
    return json.loads(json.dumps(_FROZEN_EXIT_ROWS))


def native_exit_environment(store, row):
    variables = {'recipe': 'THRUM_RECIPE', 'reconstruction': 'THRUM_RECONSTRUCTION',
                 'display': 'THRUM_MAC_EDR', 'governor': 'THRUM_GOVERNOR', 'culling': 'THRUM_CULLING'}
    env = {key: value for key, value in os.environ.items() if not key.startswith('THRUM_')}
    env.update({key: os.environ[key] for key in ('THRUM_BACKGROUND', 'THRUM_DISPLAY', background_launch.VIRTUAL_ID)
                if key in os.environ})
    env.update(THRUM_ASSET_STORE=str(store), THRUM_SCENE='exit')
    env.update({variables[key]: value for key, value in row['select'].items()})
    return env


def identities(web, built, *, web_root=WEB):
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


def store_root(store):
    """The generation-1 root of a cooked store, refusing any other generation."""
    head = (store / 'HEAD').read_bytes()
    if head[:8] != b'THRMHEAD' or struct.unpack('<Q', head[16:24])[0] != 1:
        raise Failure(f'the cooked store {store} is not at generation 1')
    return head[24:56].hex()


def cook_exit(run, source, expected_root):
    store = run / 'store'
    with (run / 'cook.log').open('w') as log:
        if bounded([str(COOK), 'cook', str(source), str(store)], log, 120, cwd=REPO):
            raise Failure(f'exit cook failed (see {run / "cook.log"})')
    if store_root(store) != expected_root:
        raise Failure('exit cooked root differs from the route')
    return store


def require_drawn_exit_publication(observed, route_data, label):
    expected = {'cooked_root': route_data['cooked_root'], 'generation': route_data['cooked_generation']}
    if observed != expected or type(observed['generation']) is not int:
        raise Failure(f'{label}: drawn publication {observed}, expected {expected}')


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


def bounded(command, log, seconds, **options):
    try:
        return subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, timeout=seconds, **options).returncode
    except subprocess.TimeoutExpired:
        raise Failure(f'{Path(command[0]).name} exceeded {seconds} s') from None


def locked_capture(resource, command):
    script = os.environ.get('ORCHESTRATE_SCRIPT')
    if not script:
        raise Failure('set ORCHESTRATE_SCRIPT to agent_loop.py for the capture resource locks')
    return [sys.executable, script, 'lock', resource, '--', *command]


def bounded_capture(resource, command, log, seconds, **options):
    if resource is None:
        return bounded(command, log, seconds, **options)
    guarded = [sys.executable, str(Path(__file__).resolve()), '_capture-deadline',
               str(seconds), *map(str, command)]
    code = subprocess.run(locked_capture(resource, guarded), stdout=log,
                          stderr=subprocess.STDOUT, **options).returncode
    if code == 124:
        raise Failure(f'{Path(command[0]).name} exceeded {seconds} s under the {resource} lock (see {log.name})')
    return code


def capture_deadline(seconds, command):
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


def main():
    args = sys.argv[1:]
    if args[:1] == ['_capture-deadline']:
        raise SystemExit(capture_deadline(float(args[1]), args[2:]))
    if args[:1] == ['frames'] and '--check-cost' in args:
        from showcase_cost import check
        stage = args[args.index('--check-cost') + 1]
        target = args[args.index('--target') + 1]
        check(stage, target)
        return
    if not args:
        print('usage: run_v1_showcase.py <command> [args...] (forwards to scripts/game_gate.py v1-game)', file=sys.stderr)
        raise SystemExit(2)
    gate = Path(__file__).resolve().parent / 'game_gate.py'
    raise SystemExit(subprocess.run([sys.executable, str(gate), 'v1-game', *args], cwd=REPO).returncode)


if __name__ == '__main__':
    main()
