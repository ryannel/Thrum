#!/usr/bin/env python3
"""Cost record for the river solve (RIVERS M1.8, WP7.9).

`record` (default `--scene valley`) builds the solver in release, solves the M1.1 test valley at
0.25 m cells on one thread and on all of the machine's, and writes the working folder's
.orchestrate/evidence/RIVERS/river-cost.json with the wet cells, steps, cell updates and seconds,
the commit, the load on the machine and the build. It compares the cell updates with part 5 of
tests/fixtures/rivers/river_proof.py.

`record --scene island` and `check --scene island` build `water-scene` in release, run
`--prepare-rivers` to solve both island rivers (Spring stream and Lake river), and write/validate
`.orchestrate/evidence/RIVERS/WP7/island-solve-cost.json` under shared load.

`check` fails only when the solve cannot be measured or the record lacks a field. No figure in
the record decides anything; it is a record, not a gate (brief decision 3).
"""
import argparse
import json
import os
import platform
import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RECORD = ROOT / 'tests/fixtures/rivers/river-cost.json'
TAKE = ROOT / '.orchestrate/evidence/RIVERS/river-cost.json'
ISLAND_TAKE = ROOT / '.orchestrate/evidence/RIVERS/WP7/island-solve-cost.json'
FIELDS = ('wet_cells', 'steps', 'cell_updates', 'seconds')
TOP = ('commit', 'load', 'build', 'runs', 'part5_comparison')
# Part 5: a 350 m stream 4 m wide at 0.25 m cells, 22,400 wet cells and about 24,267 steps, so
# 544 million cell updates for each flow sample.
PART5 = {'wet_cells': 22400, 'steps': 24267, 'cell_updates': 544e6}


def run(*args, **kw):
    return subprocess.run(args, cwd=ROOT, check=True, text=True, capture_output=True, **kw).stdout.strip()


def build():
    run('cargo', 'build', '--locked', '--offline', '--release', '-p', 'thrum-river-model',
        '--example', 'valley_cost')


def measure(threads):
    out = run('cargo', 'run', '--locked', '--offline', '--release', '-q', '-p', 'thrum-river-model',
              '--example', 'valley_cost', '--', '0.25', str(threads))
    row = json.loads(out.splitlines()[-1])
    for f in FIELDS:
        if not (isinstance(row.get(f), (int, float)) and row[f] > 0):
            raise SystemExit(f'river cost: the solve reported no {f}: {row}')
    return row


def machine():
    try:
        cpu = run('sysctl', '-n', 'machdep.cpu.brand_string')
    except (OSError, subprocess.CalledProcessError):
        cpu = platform.processor()
    return {'cpu': cpu, 'system': platform.platform(), 'logical_cpus': os.cpu_count()}


def record():
    build()
    load_before = os.getloadavg()
    runs = [measure(1), measure(0)]
    load_after = os.getloadavg()
    dirty = bool(run('git', 'status', '--porcelain', '--', 'crates', 'Cargo.toml', 'Cargo.lock'))
    one = runs[0]
    per_wet = one['cell_updates'] / one['wet_cells']
    rec = {
        'what': 'A solve of the RIVERS M1.1 test valley (48 m by 14 m, 0.3 m3/s) at 0.25 m cells, '
                'from pools filled to their sills, to the first profile\'s stopping rule.',
        'commit': run('git', 'rev-parse', 'HEAD'),
        'solver_sources_dirty': dirty,
        'build': 'release (cargo --release, opt-level 3)',
        'rustc': run('rustc', '--version'),
        'machine': machine(),
        'load': {'before_1_5_15_min': [round(v, 2) for v in load_before],
                 'after_1_5_15_min': [round(v, 2) for v in load_after],
                 'note': 'Other builders share this Mac, so seconds are noisy; cell updates are exact.'},
        'runs': runs,
        'part5_comparison': {
            'part5': PART5,
            'part5_updates_per_wet_cell': round(PART5['cell_updates'] / PART5['wet_cells']),
            'valley_updates_per_wet_cell': round(per_wet),
            'valley_steps': one['steps'],
            'words': (f"The valley takes {one['steps']} steps and {one['cell_updates'] / 1e6:.1f} million cell "
                      f"updates for {one['wet_cells']} wet cells, {per_wet:.0f} updates a wet cell. Part 5 "
                      f"estimated 24,267 steps for a 350 m stream, {PART5['cell_updates'] / PART5['wet_cells']:.0f} "
                      "updates a wet cell, scaled from a 120 m section; the valley is 40 m long, so it needs "
                      "fewer steps for its signals to cross it, and its updates also count the dry cells "
                      "beside the water that each step works on."),
        },
    }
    TAKE.parent.mkdir(parents=True, exist_ok=True)
    TAKE.write_text(json.dumps(rec, indent=2) + '\n')
    print(json.dumps(rec, indent=2))


def check():
    if not RECORD.exists():
        raise SystemExit(f'river cost: no committed record at {RECORD.relative_to(ROOT)}')
    rec = json.loads(RECORD.read_text())
    missing = [k for k in TOP if k not in rec]
    if 'release' not in str(rec.get('build', '')):
        missing.append('build: release')
    if not rec.get('runs') or any(f not in r for r in rec['runs'] for f in FIELDS):
        missing.append('runs: ' + ', '.join(FIELDS))
    if missing:
        raise SystemExit('river cost: the record lacks ' + '; '.join(missing))
    build()
    row = measure(0)
    print(f"river cost: record at {rec['commit'][:10]} complete; measured now: {row['wet_cells']} wet cells, "
          f"{row['steps']} steps, {row['cell_updates']} cell updates, {row['seconds']:.2f} s")


def measure_island():
    run('cargo', 'build', '--locked', '--offline', '--release', '-p', 'water-scene', '--bin', 'water-scene')
    load_before = os.getloadavg()
    with tempfile.TemporaryDirectory(prefix='island-solve-') as directory:
        solved = subprocess.run(
            ['cargo', 'run', '--locked', '--offline', '--release', '-q', '-p', 'water-scene',
             '--bin', 'water-scene', '--', '--prepare-rivers', directory],
            cwd=ROOT, check=True, text=True, capture_output=True,
        )
        by_name = {}
        for name, gauge, seconds, steps, rate, imbalance in re.findall(
            r'river sample (.+?) gauge=([\d.]+) seconds=([\d.]+) steps=(\d+) '
            r'level_rate=([\d.e+-]+) imbalance=([\d.e+-]+)', solved.stderr
        ):
            by_name.setdefault(name, []).append({
                'gauge': float(gauge),
                'seconds': float(seconds),
                'steps': int(steps),
                'level_rate': float(rate),
                'imbalance': float(imbalance),
            })
        keys = [line.strip() for line in solved.stdout.splitlines() if line.strip()]
        if len(keys) != 2:
            raise SystemExit(f'river cost (island): expected 2 river keys, got {keys}')
        river_files = []
        for name, key in zip(('Spring stream', 'Lake river'), keys, strict=True):
            path = Path(directory) / f'{key}.river'
            samples = by_name.get(name, [])
            if not path.exists() or not samples:
                raise SystemExit(f'river cost (island): missing solve output for {name}')
            river_files.append({
                'name': name,
                'key': key,
                'bytes': path.stat().st_size,
                'samples': samples,
            })
    load_after = os.getloadavg()
    total_seconds = round(sum(s['seconds'] for f in river_files for s in f['samples']), 3)
    rec = {
        'scene': 'island',
        'what': 'Release CPU solve of both island rivers (Spring stream and Lake river) under shared load.',
        'commit': run('git', 'rev-parse', 'HEAD'),
        'build': 'release (cargo --release, opt-level 3)',
        'rustc': run('rustc', '--version'),
        'machine': machine(),
        'load': {
            'before_1_5_15_min': [round(v, 2) for v in load_before],
            'after_1_5_15_min': [round(v, 2) for v in load_after],
            'note': 'Other builders share this Mac, so seconds are noisy; step counts and file sizes are exact.',
        },
        'total_solve_seconds': total_seconds,
        'river_files': river_files,
    }
    ISLAND_TAKE.parent.mkdir(parents=True, exist_ok=True)
    ISLAND_TAKE.write_text(json.dumps(rec, indent=2) + '\n')
    return rec


def validate_island(rec):
    for key in ('commit', 'build', 'load', 'machine', 'river_files'):
        if key not in rec:
            raise SystemExit(f'river cost (island): record lacks {key}')
    if 'release' not in str(rec['build']):
        raise SystemExit('river cost (island): build must be release')
    files = rec['river_files']
    if [len(f['samples']) for f in files] != [3, 5]:
        raise SystemExit(f'river cost (island): unexpected sample counts {[len(f["samples"]) for f in files]}')
    for f in files:
        if f['bytes'] <= 0 or any(s['steps'] <= 0 or s['seconds'] <= 0 for s in f['samples']):
            raise SystemExit(f'river cost (island): invalid file metrics for {f["name"]}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['record', 'check'])
    parser.add_argument('--scene', choices=['valley', 'island'], default='valley')
    args = parser.parse_args()
    if args.scene == 'island':
        rec = measure_island()
        validate_island(rec)
        summary = ', '.join(
            f"{f['name']}: {len(f['samples'])} samples, {f['bytes']} B, "
            f"{sum(s['seconds'] for s in f['samples']):.2f} s"
            for f in rec['river_files']
        )
        print(f"PASS island river solve record at {rec['commit'][:10]}: {summary} -> {ISLAND_TAKE.relative_to(ROOT)}")
    elif args.action == 'record':
        record()
    else:
        check()
