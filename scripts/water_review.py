"""Persist one complete cost take and judge only that take's operator responses."""
import hashlib
import json
import subprocess
import time
import uuid


def source_state(root, scene, showcase):
    """Fingerprint committed module inputs only. Never reuse an edited checkout's take."""
    paths = ['scripts/water_cost.py', 'scripts/water_review.py', 'examples/water',
             'crates/thrum-water', 'crates/thrum-water-model', 'crates/thrum-sea',
             'crates/thrum-sea-model', 'tests/fixtures/waters']
    if scene.startswith('river') or scene == 'fall':
        paths.extend(['crates/thrum-river-model', 'tests/fixtures/rivers'])
    if scene.startswith('rain-'):
        paths.extend(['crates/thrum-rain-model', 'tests/fixtures/puddles'])
    if scene in ('rain-slanted-shelter', 'rain-moving-boat'):
        paths.extend(['crates/thrum-app', 'crates/thrum-cloud-model', 'crates/thrum-clouds',
                      'crates/thrum-render', 'crates/thrum-asset-gpu'])
    if showcase:
        paths.extend(f'examples/v1-game/routes/{route}.json'
                     for route in ('exit-flythrough', 'exit-held', 'exit-fast-yaw'))

    def git(*args):
        return subprocess.check_output(['git', *args], cwd=root)

    commit = git('rev-parse', 'HEAD').decode().strip()
    if git('status', '--porcelain', '--untracked-files=all', '--', *paths):
        return commit, None
    tree = git('ls-tree', '-r', '-z', commit, '--', *paths)
    return commit, hashlib.sha256(tree).hexdigest()


def prior(path):
    """Preserve historical text without giving it any authority over a new take."""
    data = json.loads(path.read_text())
    data['historical_investigation_author'] = 'script'
    return data


def flags(data, path):
    """Walk live measurement groups, excluding historical summaries and raw frame arrays."""
    if isinstance(data, list):
        for index, row in enumerate(data):
            yield from flags(row, f'{path}/{index}')
    if not isinstance(data, dict):
        return
    dimensions = ('view', 'recipe', 'arm', 'water', 'rings', 'phase', 'tick_frame',
                  'tick', 'batch', 'baseline', 'comparison', 'pass', 'pass_name', 'term', 'measure')

    def describe(row):
        return ''.join(f' {key}={row[key]}' for key in dimensions
                       if isinstance(row.get(key), (str, bool, int)))

    for key, value in data.items():
        if key in ('investigations', 'tripwire_investigations'):
            prefix = path + (describe(data) if 'tick_frame' in data else '')
            if isinstance(value, dict):  # Shallow light groups by measured term.
                for term in value:
                    yield f'{prefix} {term}'
            else:
                for item in value:
                    wire = item.get('wire') or item['tripwire']
                    detail = item.get('measurement')
                    label = detail.get('pass') if isinstance(detail, dict) else None
                    yield f'{prefix} {wire}{describe(item)}' + (f' pass={label}' if label else '')
        elif key not in ('prior', 'previous', 'history', 'historical_comparison', 'prior_summary',
                         'wp3', 'wp4', 'wp5', 'wp5_historical', 'frames', 'submitted', 'record', 'take',
                         'island_record', 'channel_record', 'passes_ms'):
            yield from flags(value, f'{path}{describe(data)}/{key}' if key in ('arms', 'views') else f'{path}/{key}')


def digest(record):
    return hashlib.sha256(json.dumps(record, sort_keys=True, allow_nan=False).encode()).hexdigest()


def judge(record, path):
    answers = path.with_suffix('.dispositions.json')
    print(f"Judging {path} (record {record['id']})")
    pending = set(flags(record['measurement'], record['options']['scene']))
    if answers.exists():
        response = json.loads(answers.read_text())
        if not isinstance(response, dict) or response.get('record') != record['id']:
            raise ValueError(f'{answers}: stale record')
        rows = response.get('dispositions')
        if not isinstance(rows, list):
            raise ValueError(f'{answers}: expected dispositions list')
        for row in rows:
            if not isinstance(row, dict):
                raise ValueError(f'{answers}: invalid disposition')
            for key in ('finding', 'follow_up'):
                if not isinstance(row.get(key), str) or not row[key].strip():
                    raise ValueError(f'{answers}: missing {key}')
            names = row.get('flags')
            if not isinstance(names, list) or not names:
                raise ValueError(f'{answers}: expected flags')
            for name in names:
                if not isinstance(name, str) or name not in pending:
                    raise ValueError(f'{answers}: stale or repeated flag {name}')
                pending.remove(name)
            print(f"{answers} {names} {row['finding']} → {row['follow_up']}")
    if pending:
        raise ValueError(f'{answers}: open flags\n' + '\n'.join(sorted(pending)))
    print(f'PASS {path}')


def check(root, directory, options, measure):
    scene = options['scene']
    commit, sources = source_state(root, scene, options['extent'])
    directory.mkdir(parents=True, exist_ok=True)
    if sources:
        for path in sorted(directory.glob('*.take.json'), reverse=True):
            record = json.loads(path.read_text())
            if record.get('options') == options and record.get('sources') == sources:
                checksum = record.pop('checksum', None)
                if checksum != digest(record):
                    raise ValueError(f'{path}: modified cost record')
                return judge(record, path)

    measurement = measure()
    if not measurement:
        raise ValueError(f'{scene}: missing measurement')
    if source_state(root, scene, options['extent']) != (commit, sources):
        sources = None
    identity = uuid.uuid4().hex
    record = dict(id=identity, commit=commit, sources=sources, options=options,
                  measurement=measurement)
    record = json.loads(json.dumps(record, allow_nan=False))
    record['checksum'] = digest(record)
    path = directory / f'{time.time_ns()}-{identity}.take.json'
    staging = path.with_suffix('.tmp')
    staging.write_text(json.dumps(record, indent=2, allow_nan=False) + '\n')
    staging.replace(path)
    if not sources:
        print('Uncommitted or changing inputs. This record cannot be reused.')
    judge(record, path)
