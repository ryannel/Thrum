"""Exercise the production motion CLI contract with controlled build and matrix stages."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from types import SimpleNamespace
from unittest.mock import patch

root = Path.cwd()
sys.path = [path for path in sys.path if Path(path).resolve() != root / 'scripts']
import exact_baselines as verifier
assert sys.argv[1:3] == ['motion', '--reservation']
token = sys.argv[3]
common = Path(verifier.git('rev-parse', '--path-format=absolute', '--git-common-dir', root=root))
state = common / 'orchestrate'
quiet = state / 'quiet.json'
claim = json.loads(quiet.read_text())
assert claim['motion_token'] == token
assert (state / 'locks/gpu').is_dir()
holds = [json.loads(path.read_text()) for path in (state / 'locks/gpu').glob('*.hold')]
assert any(row['pid'] == claim['scheduler_pid'] and row['use'] == 'alone' for row in holds)
case = (state / 'fixture-mode').read_text()
assert verifier.git('rev-parse', 'HEAD', root=root) == claim['revision']


def cleanup_stage():
    (state / 'verifier-pid').write_text(str(os.getpid()))
    command = """
import os, signal, sys, time
from pathlib import Path
state = Path(sys.argv[1])
signal.signal(signal.SIGTERM, lambda *_: (state / 'cleaning-motion').touch())
marker = state / 'live-motion-pid'
marker.write_text(str(os.getpid()))
marker.replace(state / 'live-motion')
while not (state / 'release-motion').exists(): time.sleep(0.02)
"""
    scope = {'start_new_session': True} if case == 'interrupt-detached' else {'process_group': 0}
    child = subprocess.Popen([sys.executable, '-c', command, str(state)], **scope)
    deadline = time.monotonic() + 10
    while not (state / 'live-motion').exists() and time.monotonic() < deadline:
        time.sleep(0.02)
    assert (state / 'live-motion').exists()
    return child


def stage(command, *, root, environment, stream, name, output, baseline, motion):
    assert motion
    assert name in ('native-build', 'cooker-build', 'cook', *verifier.NATIVE_MATRICES)
    if name == 'native-build':
        binary = root / 'target/release/v1-game'
        binary.parent.mkdir(parents=True, exist_ok=True)
        binary.write_bytes(b'fixture engine')
    if name not in verifier.NATIVE_MATRICES:
        return 0
    assert command[command.index('--selection') + 1] == 'realtime'
    directory = Path(command[command.index('--output') + 1])
    directory.mkdir()
    manifest = {'passed': True, 'comparisons': {}, 'failures': [],
                'runs': {arm: {'complete': True} for arm in verifier.matrix_arms(name, 'realtime')},
                'revision': claim['revision'], 'binary_sha256': verifier.sha(root / 'target/release/v1-game'),
                'diff_sha256': hashlib.sha256(b'').hexdigest()}
    code = 0
    if name == 'apple_tile_m1' and case in ('interrupt-live', 'interrupt-detached'):
        cleanup_stage().wait()
    if name == 'apple_tile_m2':
        if case in ('interrupted', 'interrupted-corrupt'):
            quiet.unlink()
        if case in ('corrupt', 'interrupted-corrupt', 'orphan-corrupt'):
            if case == 'orphan-corrupt':
                cleanup_stage()
            print('render-stall-motion: producer frame digest differs', file=stream)
            code = 1
        if case in ('incomplete', 'contradictory-unjudged', 'incomplete-wrong-revision'):
            condition = 'apple-tile-route-motion: writer deadline'
            manifest.update(passed=False, could_not_judge=True,
                            incomplete_capture=condition, failures=[condition])
            if case != 'contradictory-unjudged':
                manifest['runs'].pop('apple-tile-route-motion')
            code = 75
        if case == 'contradictory-pass':
            manifest['runs']['apple-tile-route-motion']['complete'] = False
        if case in ('wrong-revision', 'incomplete-wrong-revision'):
            manifest['revision'] = 'another-revision'
    verifier.save(directory / 'manifest.json', manifest)
    return code


baselines = {'covered_paths': ['scripts/'], 'baselines': [{'id': 'native', 'owner': 'APPLE-TILE',
                            'comparisons': [f'scripts/{name}.py' for name in verifier.NATIVE_MATRICES]}]}
with patch.object(verifier, 'registry', return_value=baselines), \
        patch.object(verifier, 'run_stage', side_effect=stage), \
        patch.object(verifier, 'git_version_command', return_value='fixture'), \
        patch.object(verifier.shutil, 'disk_usage', return_value=SimpleNamespace(free=64 * 1024**3)), \
        patch('run_v1_showcase.store_root', return_value='fixture cooked root'):
    raise SystemExit(verifier.capture(root, motion=True, reservation=token))
