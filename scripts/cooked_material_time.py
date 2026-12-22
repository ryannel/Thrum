#!/usr/bin/env python3
"""COOKED-DRAW WP5 / WP6 checks: cooked material hooks read the committed world time.

Usage: python3 scripts/cooked_material_time.py {cpu | rigid mac | rigid web | foliage mac | foliage web} [--output DIR]

`cpu` runs the device-free clock and hooked-variant compile tests. `rigid mac` / `foliage mac`
need Metal: they build examples/cooked-scroll with its `probe` feature, cook its assets and run,
for the Indirect and Direct draw paths, two fixed T2 sequences on the 10 ms world clock (run a:
ticks to 100, a world pause with fresh draws at later host times, resume to 200; run b: a replay
from tick zero on another draw schedule), then four order-balanced capture-off cost repeats, each
drawing the hooked and the unhooked scene alternately at every opportunity in one process.
`rigid web` / `foliage web` need hardware Chrome WebGPU and run the same sequences through the
browser page. Each then verifies its records and writes `summary.json` in the output folder
(default `tmp/wp5-<target>` for rigid, `tmp/wp6-<target>` for foliage).
"""
import argparse
import hashlib
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
EXAMPLE = REPO / 'examples/cooked-scroll'
EXTENT = (1280, 720)
# examples/cooked-scroll/src/scene.rs: camera, cards, pool level.
EYE, TARGET, FOV = (0.0, 1.2, 2.0), (0.0, 0.0925, -9.0), 40.0
# Per-suite cards: name -> (origin, size, scrolls, cutout).
SUITES = {
    'rigid': {
        'scroll': ((-1.1, 0.2, -9.0), (1.6, 2.4), True, False),
        'control': ((1.1, 0.2, -9.0), (1.6, 2.4), False, False),
    },
    'foliage': {
        'solid_full': ((-4.9, 0.2, -9.0), (1.2, 2.4), True, False),
        'solid_reduced': ((-3.5, 0.2, -9.0), (1.2, 2.4), True, False),
        'cutout_full': ((-2.1, 0.2, -9.0), (1.2, 2.4), True, True),
        'cutout_reduced': ((-0.7, 0.2, -9.0), (1.2, 2.4), True, True),
        'control': ((1.1, 0.2, -9.0), (1.6, 2.4), False, False),
    },
}
LEVEL = 0.025
TICK_S = 0.01
# Capture-off tripwire (as COOKED-DRAW WP8.2): best repeat's 10th-percentile frame, hooked at
# most 1.25 x unhooked + 0.1 ms, over at least four order-balanced repeats with a load record.
TRIP_RATIO, TRIP_MS, REPEATS = 1.25, 0.10, 4
PATHS = {'indirect': 'Indirect', 'direct': 'Direct'}


def run(command, **kwargs):
    print('+', ' '.join(str(part) for part in command), flush=True)
    return subprocess.run(command, cwd=REPO, check=True, **kwargs)


# --- Geometry -------------------------------------------------------------------------------

def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def unit(a):
    length = math.sqrt(dot(a, a))
    return [x / length for x in a]


FORWARD = unit(sub(TARGET, EYE))
RIGHT = unit(cross(FORWARD, [0.0, 1.0, 0.0]))
UP = cross(RIGHT, FORWARD)
FOCAL = 1.0 / math.tan(math.radians(FOV) / 2)


def pixel(point):
    """Pixel centre coordinates of a world point through the fixed camera."""
    d = sub(point, EYE)
    z = dot(d, FORWARD)
    x = FOCAL * dot(d, RIGHT) / z / (EXTENT[0] / EXTENT[1])
    y = FOCAL * dot(d, UP) / z
    return ((x + 1) / 2 * EXTENT[0], (1 - y) / 2 * EXTENT[1])


def card_point(suite, card, u, v, reflected):
    (cx, base, z), (w, h), _, _ = SUITES[suite][card]
    point = [cx + (u - 0.5) * w, base + (1 - v) * h, z]
    if reflected:
        point[1] = 2 * LEVEL - point[1]
    return point


def band(v, seconds):
    """The documented scroll: fract(v - 0.25 * seconds) < 0.125."""
    return (v - 0.25 * seconds) % 1.0 < 0.125


ROWS = 32
PROBE_U = (0.35, 0.5, 0.65)
EDGE_U = (0.10, 0.90)
HOLE_V = (0.0625, 0.3125, 0.5625, 0.8125)
TOOTH_V = (0.1875, 0.4375, 0.6875, 0.9375)


def probes(suite):
    """Interior points at every row centre of each card in the main and reflected views."""
    for card in SUITES[suite]:
        for reflected in (False, True):
            for row in range(ROWS):
                v = (row + 0.5) / ROWS
                for u in PROBE_U:
                    yield card, reflected, u, v, pixel(card_point(suite, card, u, v, reflected))


def card_box(suite, card, reflected, margin=3):
    corners = [pixel(card_point(suite, card, u, v, reflected)) for u in (0, 1) for v in (0, 1)]
    xs, ys = [c[0] for c in corners], [c[1] for c in corners]
    return (math.floor(min(xs)) - margin, math.floor(min(ys)) - margin,
            math.ceil(max(xs)) + margin, math.ceil(max(ys)) + margin)


# --- Image classification -------------------------------------------------------------------

def rgb(image, x, y):
    offset = (y * EXTENT[0] + x) * 4
    return image[offset], image[offset + 1], image[offset + 2]


def classify(colour):
    r, g, b = colour
    if r > 170 and g > 150 and r - b > 80:
        return 'band'
    if max(r, g, b) < 110 and abs(r - b) < 25:
        return 'card'
    return 'uncovered'


def probe_class(image, px, py):
    x, y = int(px), int(py)
    classes = {classify(rgb(image, x + dx, y + dy)) for dx in (-1, 0, 1) for dy in (-1, 0, 1)}
    return classes.pop() if len(classes) == 1 else 'mixed'


def mask(image, suite):
    """Each probe's class, required to agree over its 3x3 neighbourhood."""
    return [(card, reflected, u, v, probe_class(image, px, py))
            for card, reflected, u, v, (px, py) in probes(suite)]


def expected(seconds, suite):
    cards = SUITES[suite]
    return [(card, reflected, u, v,
             'band' if band(v, seconds if cards[card][2] else 0.0) else 'card')
            for card, reflected, u, v, _ in probes(suite)]


def check_cutout_pattern(verdict, image, seconds, where, file_name):
    """Verify cutout notches are alpha-discarded while teeth and solid edges stay covered."""
    for card, (_, _, scrolls, cutout) in SUITES['foliage'].items():
        if not scrolls:
            continue
        for reflected in (False, True):
            for u in EDGE_U:
                for v in HOLE_V:
                    got = probe_class(image, *pixel(card_point('foliage', card, u, v, reflected)))
                    if cutout:
                        verdict.check(got == 'uncovered',
                                      f'{where}: {file_name} {card} reflected={reflected} '
                                      f'hole ({u},{v}) was {got}, expected uncovered')
                    else:
                        want = 'band' if band(v, seconds) else 'card'
                        verdict.check(got == want,
                                      f'{where}: {file_name} {card} reflected={reflected} '
                                      f'solid edge ({u},{v}) was {got}, expected {want}')
                for v in TOOTH_V:
                    got = probe_class(image, *pixel(card_point('foliage', card, u, v, reflected)))
                    want = 'band' if band(v, seconds) else 'card'
                    verdict.check(got == want,
                                  f'{where}: {file_name} {card} reflected={reflected} '
                                  f'tooth ({u},{v}) was {got}, expected {want}')


def scroll_boxes(suite):
    return [card_box(suite, card, reflected)
            for card, (_, _, scrolls, _) in SUITES[suite].items() if scrolls
            for reflected in (False, True)]


def outside_scroll(a, b, suite):
    """Pixels that differ outside the scrolling cards' main and reflected boxes."""
    boxes = scroll_boxes(suite)
    differing = 0
    width = EXTENT[0]
    for y in range(EXTENT[1]):
        row = slice(y * width * 4, (y + 1) * width * 4)
        if a[row] == b[row]:
            continue
        for x in range(width):
            if any(x0 <= x <= x1 and y0 <= y <= y1 for x0, y0, x1, y1 in boxes):
                continue
            o = (y * width + x) * 4
            if a[o:o + 4] != b[o:o + 4]:
                differing += 1
    return differing


def coverage(image, suite):
    """Covered (card or band) pixels inside the scrolling cards' boxes."""
    covered = []
    for x0, y0, x1, y1 in scroll_boxes(suite):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                covered.append(classify(rgb(image, x, y)) != 'uncovered')
    return covered


# --- Verification ---------------------------------------------------------------------------

class Verdict:
    def __init__(self):
        self.failures, self.notes = [], []

    def check(self, ok, message):
        if not ok:
            self.failures.append(message)
        return ok


def p10(values):
    ordered = sorted(values)
    return ordered[int(0.1 * (len(ordered) - 1))]


def verify_sequences(verdict, records, load_image, where, expect_path, suite):
    """`records` are frame rows of runs a and b: run, step, paused, tick, clock_bits, submission,
    file, draw_path, secondary_views, and the publication/hook fields."""
    by_run = {run: [r for r in records if r['run'] == run] for run in ('a', 'b')}
    for run, rows in by_run.items():
        verdict.check(rows, f'{where}: run {run} has no frames')
        submissions = [int(r['submission']) for r in rows]
        verdict.check(submissions == sorted(set(submissions)),
                      f'{where}: run {run} submissions are not fresh and increasing')
        for r in rows:
            bits = int(r['clock_bits'], 16)
            want = struct.unpack('<I', struct.pack('<f', int(r['tick']) * 0.01))[0]
            verdict.check(bits == want, f'{where}: run {run} step {r["step"]} tick {r["tick"]} '
                                        f'clock {bits:#010x}, expected {want:#010x}')
            verdict.check(r['draw_path'] == expect_path,
                          f'{where}: run {run} step {r["step"]} drew {r["draw_path"]}')
            verdict.check(r['secondary_views'] == '1',
                          f'{where}: run {run} step {r["step"]} drew no reflected view')
            if suite == 'foliage':
                for key, expected_count in (
                    ('foliage_forward', '4'),
                    ('foliage_cutout', '2'),
                    ('foliage_instances', '4'),
                    ('foliage_secondary_draws', '4'),
                    ('foliage_secondary_instances', '4'),
                ):
                    verdict.check(r.get(key) == expected_count,
                                  f'{where}: run {run} step {r["step"]} {key}={r.get(key)}, '
                                  f'expected {expected_count}')
        # Native records name hook swaps and publications; the page's receipt counts creations
        # and copies instead (verify_web).
        for key in ('swaps', 'drawn'):
            if rows and key in rows[0]:
                verdict.check(len({r[key] for r in rows}) == 1, f'{where}: run {run} {key} changed')
        if rows and 'recorded_material' in rows[0]:
            verdict.check(all(r['recorded_material'] == 'None' for r in rows),
                          f'{where}: run {run} recorded a new hook request')
    a, b = by_run['a'], by_run['b']
    paused = [r for r in a if r['paused'] == 'true']
    verdict.check(len(paused) >= 3 and all(r['tick'] == '100' for r in paused),
                  f'{where}: run a did not hold tick 100 across at least three paused draws')
    verdict.check(len({r['observation_ms'] for r in paused}) == len(paused),
                  f'{where}: paused draws were not at distinct host times')
    checked = {}
    for tick in (0, 100, 200):
        rows = [r for r in a + b if int(r['tick']) == tick]
        verdict.check(any(r['run'] == 'a' for r in rows) and any(r['run'] == 'b' for r in rows),
                      f'{where}: tick {tick} missing from a run')
        seconds = tick * TICK_S
        want = expected(seconds, suite)
        hashes = set()
        for r in rows:
            image = load_image(r['file'])
            hashes.add(hashlib.sha256(image).hexdigest())
            got = mask(image, suite)
            wrong = [(g, w) for g, w in zip(got, want) if g != w]
            verdict.check(not wrong, f'{where}: {r["file"]} (tick {tick}) has {len(wrong)} probes '
                                     f'off the expected mask, first {wrong[:2]}')
            if suite == 'foliage':
                check_cutout_pattern(verdict, image, seconds, where, r['file'])
        # Fixed camera, light, exposure and sampling: equal endpoints give the same image,
        # whether drawn fresh while paused or replayed on another schedule.
        verdict.check(len(hashes) == 1, f'{where}: tick {tick} images differ between draws')
        verdict.check(len({r['clock_bits'] for r in rows}) == 1,
                      f'{where}: tick {tick} clock bits differ between runs')
        checked[tick] = {'frames': len(rows), 'distinct_images': len(hashes),
                         'band_probes': sum(1 for *_, c in want if c == 'band')}
    # Stationary control and coverage: tick 100 against tick 200 in run a.
    first = load_image(next(r['file'] for r in a if r['tick'] == '100'))
    last = load_image(next(r['file'] for r in a if r['tick'] == '200'))
    outside = outside_scroll(first, last, suite)
    verdict.check(outside == 0, f'{where}: {outside} pixels outside the scrolling cards changed')
    verdict.check(coverage(first, suite) == coverage(last, suite),
                  f'{where}: scrolling card coverage changed')
    verdict.check(mask(first, suite) != mask(last, suite), f'{where}: the band did not move')
    return checked


def verify_creations(verdict, rows, where):
    by = {r['run']: r for r in rows}
    for run in ('a', 'b'):
        before, after = by.get(f'{run}-before'), by.get(f'{run}-after')
        if not verdict.check(before and after, f'{where}: run {run} creation records missing'):
            continue
        for key in ('play_pipeline_events', 'pipeline_events', 'play_shader_modules',
                    'play_render_pipelines', 'play_compute_pipelines', 'violations'):
            verdict.check(before[key] == after[key],
                          f'{where}: run {run} {key} {before[key]} -> {after[key]} during the sequence')
        verdict.check(int(after['frames']) > int(before['frames']), f'{where}: run {run} drew no frames')


def tripwire(verdict, hooked, control, where, report):
    if not verdict.check(len(hooked) >= REPEATS and len(control) >= REPEATS,
                         f'{where}: fewer than {REPEATS} repeats per arm'):
        return
    for name in hooked[0]:
        a = [r[name] for r in hooked]
        b = [r[name] for r in control]
        if not verdict.check(all(len(x) >= 60 and all(math.isfinite(v) for v in x) for x in a + b),
                             f'{where} {name}: missing or non-finite timings'):
            continue
        best_a, best_b = min(p10(x) for x in a), min(p10(x) for x in b)
        verdict.check(best_a <= best_b * TRIP_RATIO + TRIP_MS,
                      f'{where} {name}: hooked best p10 {best_a:.3f} ms over unhooked {best_b:.3f} ms')
        report.append(f'{where} {name}: hooked {best_a:.3f} ms, unhooked {best_b:.3f} ms (best p10)')


def table(path):
    lines = Path(path).read_text().splitlines()
    head = lines[0].split('\t')
    return [dict(zip(head, line.split('\t'))) for line in lines[1:] if line]


def order(repeat):
    # Order-balanced: the hooked arm leads in half the repeats.
    return ['on', 'off'] if repeat % 2 == 0 else ['off', 'on']


# --- Mac ------------------------------------------------------------------------------------

def mac(output, suite):
    run(['cargo', 'build', '--locked', '--offline', '--release', '-p', 'cooked-scroll',
         '--features', 'probe', '-p', 'thrum-cook', '--bins'])
    target = Path(os.environ.get('CARGO_TARGET_DIR', REPO / 'target'))
    store = output / 'store'
    run([str(target / 'release/thrum-cook'), 'cook', str(EXAMPLE / 'assets'), str(store)])
    binary = str(target / 'release/cooked-scroll')

    def launch(folder, **settings):
        env = dict(os.environ, THRUM_ASSET_STORE=str(store), THRUM_SCROLL_PROOF=str(folder),
                   THRUM_SCROLL_SUITE=suite,
                   **{f'THRUM_SCROLL_{k.upper()}': v for k, v in settings.items()})
        env.pop('THRUM_MATERIAL', None)
        run([binary], env=env)

    for path in PATHS:
        launch(output / path / 'fixed', path=path, mode='fixed')
    # Each repeat draws both arms at every opportunity in one process, so a shared GPU's load
    # reaches both alike; the arm drawn first alternates between repeats.
    for repeat in range(REPEATS):
        folder = output / 'cost' / f'r{repeat}'
        for hook in ('on', 'off'):
            (folder / f'hook-{hook}').mkdir(parents=True, exist_ok=True)
            (folder / f'hook-{hook}' / 'load.json').write_text(
                json.dumps({'loadavg': os.getloadavg(), 'lead': order(repeat)[0]}) + '\n')
        launch(folder, path='auto', mode='cost', lead=order(repeat)[0])
    verify_mac(output, suite)


def verify_mac(output, suite):
    verdict, report = Verdict(), []
    summary = {'target': 'mac-metal', 'suite': suite, 'commit': commit(), 'paths': {}}
    for path, expect in PATHS.items():
        folder = output / path / 'fixed'
        where = f'mac {suite} {path}'
        rows = table(folder / 'frames.tsv')
        summary['paths'][path] = verify_sequences(
            verdict, rows, lambda name: (folder / name).read_bytes(), where, f'Some({expect})',
            suite)
        verify_creations(verdict, table(folder / 'creations.tsv'), where)
        summary['paths'][path]['adapter'] = (folder / 'adapter.txt').read_text().splitlines()[0]
    arms = {'on': [], 'off': []}
    for repeat in range(REPEATS):
        for hook in ('on', 'off'):
            folder = output / 'cost' / f'r{repeat}' / f'hook-{hook}'
            if not verdict.check((folder / 'cost.tsv').is_file() and (folder / 'load.json').is_file(),
                                 f'mac cost r{repeat} hook-{hook}: missing records'):
                continue
            rows = table(folder / 'cost.tsv')[30:]
            if hook == 'on':
                ticks = [int(r['tick']) for r in rows]
                verdict.check(len(set(r['clock_bits'] for r in rows)) > len(rows) // 2,
                              f'mac cost r{repeat}: the hooked clock did not advance')
                verdict.check(ticks == sorted(ticks), f'mac cost r{repeat}: ticks went backwards')
            arms[hook].append({name: [float(r[column]) for r in rows]
                               for name, column in (('gpu', 'graph_gpu_ms'), ('cpu', 'render_cpu_ms'))})
    tripwire(verdict, arms['on'], arms['off'], f'mac {suite} cost', report)
    finish(output, verdict, summary, report)


def commit():
    return subprocess.run(['git', 'rev-parse', 'HEAD'], cwd=REPO, capture_output=True,
                          text=True).stdout.strip()


def finish(output, verdict, summary, report):
    summary['tripwire'] = report
    summary['failures'] = verdict.failures
    (output / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    for line in report:
        print(line)
    if verdict.failures:
        for failure in verdict.failures:
            print('FAIL', failure, file=sys.stderr)
        sys.exit(1)


# --- Chrome ---------------------------------------------------------------------------------

def web(output, suite):
    env = dict(os.environ, THRUM_SCENE_OUTPUT=str(output / 'scene'), THRUM_SCENE_WEB_CAPTURE='1')
    log = open(output / 'scene.log', 'w')
    server = subprocess.Popen([sys.executable, 'scripts/scene_web.py', 'examples/cooked-scroll'],
                              cwd=REPO, env=env, stdout=log, stderr=subprocess.STDOUT,
                              start_new_session=True)
    try:
        url = None
        deadline = time.monotonic() + 1800
        while url is None:
            if server.poll() is not None:
                raise SystemExit(f'scene server exited: {(output / "scene.log").read_text()[-2000:]}')
            for line in (output / 'scene.log').read_text().splitlines():
                if line.startswith('SCENE_URL='):
                    url = line.split('=', 1)[1]
            if time.monotonic() > deadline:
                raise SystemExit('scene server printed no URL')
            time.sleep(1)
        # Chrome's animation frames stop while the Mac's display sleeps. A display lease wakes
        # the panel if it is asleep and keeps it lit for the run.
        run([sys.executable, 'scripts/background_launch.py', '--limit', '1500', '--', 'node',
             str(EXAMPLE / 'source/chrome.mjs'), url, str(output / 'chrome'), str(REPEATS), suite])
    finally:
        os.killpg(server.pid, 15)
        server.wait()
    verify_web(output, suite)


def verify_web(output, suite):
    verdict, report = Verdict(), []
    folder = output / 'chrome'
    summary = {'target': 'chrome-webgpu', 'suite': suite, 'commit': commit(), 'paths': {}}
    for path, expect in PATHS.items():
        receipt = json.loads((folder / path / 'receipt.json').read_text())
        where = f'chrome {suite} {path}'
        summary['paths'][path] = verify_sequences(
            verdict, receipt['frames'], lambda name: (folder / path / name).read_bytes(), where,
            f'Some({expect})', suite)
        summary['paths'][path]['adapter'] = receipt['adapter']
        observed = receipt['observed']
        verdict.check(not observed['adapter']['fallback'], f'{where}: software adapter')
        verdict.check(observed['errors'] == [], f'{where}: WebGPU errors {observed["errors"][:2]}')
        for run_name, counts in observed['sequence'].items():
            for key, value in counts.items():
                verdict.check(value == 0, f'{where}: run {run_name} {key} = {value} during the sequence')
    arms = {'on': [], 'off': []}
    for repeat in range(REPEATS):
        for hook in ('on', 'off'):
            path = folder / 'cost' / f'r{repeat}' / f'hook-{hook}.json'
            if not verdict.check(path.is_file(), f'chrome cost r{repeat} hook-{hook}: missing'):
                continue
            record = json.loads(path.read_text())
            verdict.check('load' in record, f'chrome cost r{repeat} hook-{hook}: no load record')
            times = record['times'][30:]
            if hook == 'on':
                verdict.check(len({t['clock'] for t in times}) > len(times) // 2,
                              f'chrome cost r{repeat}: the hooked clock did not advance')
            arms[hook].append({'queue': [t['queue_complete_ms'] for t in times],
                               'cpu': [t['cpu_ms'] for t in times]})
    tripwire(verdict, arms['on'], arms['off'], f'chrome {suite} cost', report)
    finish(output, verdict, summary, report)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('suite', choices=['cpu', 'rigid', 'foliage'])
    parser.add_argument('target', nargs='?', choices=['mac', 'web'])
    parser.add_argument('--output')
    parser.add_argument('--verify-only', action='store_true',
                        help='verify the records already in the output folder')
    args = parser.parse_args()
    if args.suite == 'cpu':
        run(['cargo', 'nextest', 'run', '--locked', '--offline', '-p', 'thrum-asset-gpu', '--lib',
             '--features', 'draw-probe', '--no-tests=fail', '-E', 'test(/clock_tests::/)'])
        print('pass cpu')
        return
    if args.target is None:
        parser.error(f'{args.suite} needs a target: mac or web')
    prefix = 'wp6' if args.suite == 'foliage' else 'wp5'
    output = (REPO / (args.output or f'tmp/{prefix}-{args.target}')).resolve()
    if not args.verify_only:
        if output.exists():
            shutil.rmtree(output)
        output.mkdir(parents=True)
    {'mac': (mac, verify_mac), 'web': (web, verify_web)}[args.target][args.verify_only](
        output, args.suite)
    print(f'pass {args.suite} {args.target}')


if __name__ == '__main__':
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode or 1)
