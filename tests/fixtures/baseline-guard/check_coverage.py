"""Audit the recorded WP4 target run, motion dispatch fixture and reference pins."""
import gzip
import hashlib
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path.cwd() / 'scripts'))
import exact_baselines as guard
from test_apple_tile_matrix_selection import expected_m1, expected_m2

APPLE_TILE_LANDINGS = (('21f336482^', '94afe6a8d'), ('9632237a9^', '94f641213'))
CLEAN = hashlib.sha256(b'').hexdigest()


def read(path):
    if path.suffix == '.gz':
        return json.loads(gzip.decompress(path.read_bytes()))
    return json.loads(path.read_text())


def entries_at(revision):
    return json.loads(guard.git('show', f'{revision}:{guard.REGISTRY}'))['baselines']


def reference_objects(entries, objects):
    refs = [entry['reference'].rstrip('/') for entry in entries]
    return {path: oid for path, oid in objects.items()
            if any(path == ref or path.startswith(ref + '/') for ref in refs)}


def verify_pins(before, after):
    old_entries, new_entries = entries_at(before), entries_at(after)
    before_tree, after_tree = guard.tree(guard.ROOT, before), guard.tree(guard.ROOT, after)
    assert [guard.definition(entry) for entry in old_entries] == [guard.definition(entry) for entry in new_entries]
    refs = reference_objects(new_entries, after_tree)
    assert refs and refs == reference_objects(old_entries, before_tree)
    for entry in new_entries:
        assert guard.pin(entry, after_tree) == entry['pin'], entry['id']
    for path in ('scripts/compare_v1_pixels.py', 'scripts/apple_tile_m1_compare_browser.py'):
        assert before_tree[path] == after_tree[path], path
    print(f'{after}: {len(refs)} retained blobs and {len(new_entries)} definitions and pins verified')
    return refs


def check(folder):
    exact_record = folder / 'candidate-record.json'
    if not exact_record.is_file():
        failed = folder / 'failed-candidate' / 'record.json'
        detail = read(failed).get('error') if failed.is_file() else 'no target run recorded'
        raise SystemExit(f'WP4.3 requires a passing candidate record. Latest failure: {detail}')
    exact = read(exact_record)
    motion = read(folder / 'quiet-dispatch.json')
    selected = {'fixed': exact, 'realtime': motion['capture']}
    revision = exact['revision']
    log = (folder / 'candidate.log').read_text()
    assert exact['passed'] is True and exact['selection'] == 'fixed' and exact['diff_sha256'] == CLEAN
    assert exact['target'] == 'mac-metal + chrome-webgpu' and exact['seconds'] > 0
    assert 'PASS fixed capture; record' in log
    assert motion['dispatch']['result'] == 'pass'
    assert motion['dispatch']['revision'] == motion['capture']['revision']
    assert motion['capture']['target'] == 'mac-metal' and motion['capture']['compiler'] == 'fixture'
    assert not any('chrome' in row['name'] for row in motion['capture']['commands'])
    for name, inventory in zip(guard.NATIVE_MATRICES, (expected_m1(), expected_m2()), strict=True):
        for tier, report in selected.items():
            arms = {event[3] for event in inventory if event[0] == tier and event[1] in ('native', 't2')}
            comparison = report['comparisons'][name]
            assert comparison['passed'] is True and set(comparison['arms']) == arms, (tier, name)
            command = next(row for row in report['commands'] if row['name'] == name)
            argv = command['command']
            assert argv[argv.index('--selection') + 1] == tier and command['exit'] == 0
        manifest = read(folder / (name + '-manifest.json.gz'))
        assert manifest['passed'] and manifest['revision'] == revision
        assert set(manifest['runs']) == set(exact['comparisons'][name]['arms'])
        assert all(row['equal'] is True for row in manifest['comparisons'].values())
        assert len(manifest['comparisons']) == exact['comparisons'][name]['comparisons']
        assert f'RUN {name}' in log
        print(f'{name}: {len(manifest["runs"])} fixed arms, {len(manifest["comparisons"])} exact comparisons and 4 realtime arms')
    entries = entries_at(revision)
    assert exact['baselines'] == [entry['id'] for entry in entries]
    wasm = exact['wasm_artifact_hashes']['v1_game_bg.wasm']
    assert len(wasm) == 64
    for entry in entries[1:]:
        name = entry['id']
        manifest = read(folder / (name + '-manifest.json.gz'))
        comparison = read(folder / (name + '-comparison.json'))
        receipt = exact['comparisons'][name]
        assert receipt['passed'] is True and receipt['instantiated_wasm_sha256'] == wasm
        assert manifest['complete'] and manifest['mode'] == 'fixed' and manifest['instantiated_wasm_sha256'] == wasm
        assert manifest['target'] == 'chrome-webgpu' and comparison['passed']
        assert [row['rgba_sha256'] for row in manifest['records']] == [row['sha256'] for row in comparison['records']]
        assert len(comparison['records']) == receipt['records'] == entry['records'] == 481
        assert f'RUN {name}\n' in log and f'RUN {name}-compare\n' in log
        print(f'{name}: 481 exact Chrome samples, Wasm {wasm}')
    for before, after in APPLE_TILE_LANDINGS:
        verify_pins(before, after)
    activation, = guard.git(
        'log', '--format=%H', '--grep=^BASELINE-GUARD WP4: Route fixed images and quiet native motion$',
        revision).splitlines()
    refs = verify_pins(f'{activation}^', revision)
    assert refs.keys() == exact['references'].keys()
    for path, oid in refs.items():
        data = subprocess.check_output(['git', 'cat-file', 'blob', oid])
        assert hashlib.sha256(data).hexdigest() == exact['references'][path], path
    code_paths = [path for entry in entries for path in entry['comparison_files']]
    assert not guard.git('diff', '--name-only', revision, 'HEAD', '--', *code_paths)
    print(f'PASS split coverage on clean {revision}')


if __name__ == '__main__':
    check(Path(sys.argv[1]))
