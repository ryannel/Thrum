"""Small CPU verifier installed as a revision's own verify --full in a fixture repository."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from uuid import uuid4

assert sys.argv[1:] == ['verify', '--full']
revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip()
common = Path(subprocess.check_output(
    ['git', 'rev-parse', '--path-format=absolute', '--git-common-dir'], text=True).strip())
orchestrate = common / 'orchestrate'
control = orchestrate / 'fixture'
mode = (control / 'mode').read_text() if (control / 'mode').exists() else ''
run = uuid4().hex
activation = Path('scripts/exact_images_dispatch.py').is_file()
assert activation or Path('legacy-only').is_file()
# Independently verify the caller owns both real repository device locks.
worker = next(p for p in (orchestrate / 'locks/exact-images-worker').glob('*.hold'))
pid = json.loads(worker.read_text())['pid']
directory = Path(os.environ['FIXTURE_WORKER'])
identity = json.loads((directory / 'identity.json').read_text())
assert identity['revision'] == revision
for resource in ('gpu', 'chrome'):
    assert any(json.loads(p.read_text())['pid'] == pid
               for p in (orchestrate / f'locks/{resource}').glob('*.hold')), resource
with (control / 'runs.jsonl').open('a') as events:
    def emit(**fields):
        events.write(json.dumps({'run': run, 'revision': revision, 'worker': pid, 'directory': str(directory),
                                 'route': 'fixed' if activation else 'legacy', **fields}) + '\n')
        events.flush()

    emit(phase='build')
    for minute in range(1, 52 if activation else 2):
        emit(phase='checkpoint', minute=minute)
        if activation and not mode and identity['run'] == 1 and minute == 44:
            (directory / '44').touch()
            while not (directory / 'release').exists():
                if (control / 'abort').exists():
                    raise RuntimeError('fixture aborted')
                if (directory / 'advance').exists():
                    (directory / '46').touch()
                time.sleep(0.03)
    reference = Path('refs/image').read_bytes()
    fresh = Path('fresh-image').read_bytes()
    passed = reference == fresh
    record = Path('tmp/baseline-guard') / f'verify-{run}' / 'record.json'
    record.parent.mkdir(parents=True)
    entries = json.loads(Path('.config/exact-baselines.json').read_text())['baselines']
    _, *browser = entries
    wasm = hashlib.sha256(b'proving bundle').hexdigest()
    comparisons = {entry['id']: {'passed': True, 'records': entry['records']} for entry in browser}
    for matrix, arms, count in (
        ('apple_tile_m1', ['apple-tile-night-linear', 'apple-tile-night-sdr', 'apple-tile-scene-linear',
                           'apple-tile-sdr', 'apple-tile-sun-linear', 'apple-tile-sun-sdr', 'portable-night-linear',
                           'portable-night-sdr', 'portable-scene-linear', 'portable-scene-linear-repeat',
                           'portable-sdr', 'portable-sdr-repeat', 'portable-sun-linear', 'portable-sun-sdr'], 14),
        ('apple_tile_m2', ['apple-tile-bgra8', 'apple-tile-bgra8-srgb', 'portable-bgra8', 'portable-bgra8-srgb'], 4),
    ):
        comparisons[matrix] = {'passed': True, 'comparisons': count}
        if activation:
            comparisons[matrix].update(selection='fixed', arms=arms)
    receipt = {'revision': revision, 'passed': passed, 'seconds': 51 if activation else 1,
               'baselines': [entry['id'] for entry in entries], 'comparisons': comparisons}
    if activation:
        receipt.update(selection='fixed', wasm_artifact_hashes={'v1_game_bg.wasm': wasm})
        for entry in browser:
            comparisons[entry['id']]['instantiated_wasm_sha256'] = wasm
    code = 0 if passed else 1
    if mode == 'first-incomplete':
        turns = {row['run'] for row in map(json.loads, (control / 'runs.jsonl').read_text().splitlines())
                 if row['revision'] == revision and row['phase'] == 'terminal'}
        if not turns:
            condition = 'writer deadline'
            receipt.update(passed=False, could_not_judge=True, incomplete_capture=condition, error=condition)
            code = 75
    if code == 1:
        receipt['error'] = 'final sample: exact byte mismatch'
    if mode == 'missing-comparison':
        comparisons.pop(browser[-1]['id'])
    record.write_text(json.dumps(receipt))
    emit(phase='terminal', passed=receipt['passed'], exit=code,
         reference=reference.hex(), fresh=fresh.hex())
raise SystemExit(code)
