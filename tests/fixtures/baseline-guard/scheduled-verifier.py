"""Small CPU verifier installed as a revision's own verify --full in a fixture repository."""
import json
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
run = uuid4().hex
activation = Path('scripts/exact_images_dispatch.py').is_file()
assert activation or Path('legacy-only').is_file()
# Independently verify the caller owns both real repository device locks.
worker = next(p for p in (orchestrate / 'locks/exact-images-worker').glob('*.hold'))
pid = json.loads(worker.read_text())['pid']
for resource in ('gpu', 'chrome'):
    assert any(json.loads(p.read_text())['pid'] == pid
               for p in (orchestrate / f'locks/{resource}').glob('*.hold')), resource
with (control / 'runs.jsonl').open('a') as events:
    def emit(**fields):
        events.write(json.dumps({'run': run, 'revision': revision, 'worker': pid,
                                 'route': 'fixed' if activation else 'legacy', **fields}) + '\n')
        events.flush()

    emit(phase='build')
    for minute in range(1, 52 if activation else 2):
        emit(phase='checkpoint', minute=minute)
        if activation and minute == 44:
            limit = time.monotonic() + 17
            while not (control / 'finish').exists():
                if time.monotonic() > limit:
                    raise RuntimeError('fixture never released checkpoint 44')
                time.sleep(0.03)
    passed = Path('refs/image').read_bytes() == Path('fresh-image').read_bytes()
    record = Path('tmp/baseline-guard') / f'verify-{run}' / 'record.json'
    record.parent.mkdir(parents=True)
    record.write_text(json.dumps({'revision': revision, 'passed': passed, 'seconds': 51 if activation else 1,
                                  **({} if passed else {'error': 'final sample: exact byte mismatch'})}))
    emit(phase='terminal', passed=passed)
raise SystemExit(0 if passed else 1)
