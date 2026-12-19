#!/usr/bin/env python3
"""VEGETATION WP9: record the two-sided orbit proof on this revision.

`record OUT` runs the CPU trace cases and the cooked-view Metal case on the
fixed shader, then on two mutations of the shared forward material (the old
front-face-only exclusion and a sign flip on N.V), each of which the Metal case
must refuse, then restores the source and writes OUT/record.json. Run the Metal
steps under the orchestrate gpu lock. The source is restored even on failure.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
SHADER = ROOT / 'crates/thrum-render/src/synthetic/forward/material_lighting.wgsl'
FIXED = '    if front_facing || scene_two_sided_material {\n'
MUTATIONS = {
    # WP1's exclusion: only one-sided front faces are lifted.
    'old-guard': ('    if front_facing && !scene_two_sided_material {\n',),
    # Reflect a two-sided normal that points away from V instead of lifting it.
    'sign-flip': ('    if scene_two_sided_material && dot(n,v) < 0.0 { n = -n; }\n'
                  '    if front_facing && !scene_two_sided_material {\n',),
}
CPU_FILTER = 'cooked_view_gpu::two_sided_trace'
METAL_CASE = 'cooked_view_gpu::a_cooked_view_matches_the_ordinary_camera_on_each_draw_path'
TRACE = re.compile(r'^(Opaque|Cutout) (front|rear): (Ok|Err)\((.*)\); flat-normal coverage (\d+) of (\d+) samples$')
TIMING = re.compile(r'^(\d+) poses, (\d+) arms, (\d+) px; drawn in ([\d.]+) s, judged in ([\d.]+) s$')


def cargo(filter_, env=None, report=None):
    import os
    environment = dict(os.environ, THRUM_REQUIRE_GPU='1', **(env or {}))
    if report:
        environment['THRUM_TWO_SIDED_REPORT'] = str(report)
    command = ['cargo', 'test', '--locked', '-p', 'thrum-asset-gpu', '--test', 'it', filter_, '--', '--nocapture']
    began = time.monotonic()
    done = subprocess.run(command, cwd=ROOT, env=environment, capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr, time.monotonic() - began


def parse(log):
    traces, timing = {}, None
    for line in log.splitlines():
        if m := TRACE.match(line.strip()):
            traces[f'{m[1]} {m[2]}'] = {'verdict': m[3], 'detail': m[4],
                                       'flat_coverage': int(m[5]), 'samples': int(m[6])}
        elif m := TIMING.match(line.strip()):
            timing = {'poses': int(m[1]), 'arms': int(m[2]), 'side_px': int(m[3]),
                      'drawn_s': float(m[4]), 'judged_s': float(m[5])}
    return traces, timing


def record(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    original = SHADER.read_text()
    if FIXED not in original:
        raise SystemExit('the fixed lift is not in the shared forward material')
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    dirty = subprocess.run(['git', 'diff', '--quiet', 'HEAD', '--', 'crates', 'scripts'], cwd=ROOT).returncode
    if dirty:
        raise SystemExit('commit the source first: the record names a revision')
    result = {'revision': revision, 'shader_sha256': hashlib.sha256(original.encode()).hexdigest(),
              'metal_case': METAL_CASE, 'cpu_filter': CPU_FILTER, 'runs': {}}
    code, log, seconds = cargo(CPU_FILTER)
    (out / 'cpu.log').write_text(log)
    passed = re.findall(r'^test (\S+) \.\.\. ok$', log, re.M)
    result['runs']['cpu'] = {'exit': code, 'passed': passed, 'seconds': round(seconds, 2)}
    # Warm once so the timed run measures the case, not the build.
    cargo(METAL_CASE)
    code, log, seconds = cargo(METAL_CASE, report=out / 'fixed')
    (out / 'metal-fixed.log').write_text(log)
    traces, timing = parse(log)
    case_s = re.search(r'finished in ([\d.]+)s', log)
    result['runs']['fixed'] = {'exit': code, 'traces': traces, 'timing': timing,
                               'case_seconds': float(case_s[1]) if case_s else None}
    try:
        for name, (replacement,) in MUTATIONS.items():
            SHADER.write_text(original.replace(FIXED, replacement))
            code, log, seconds = cargo(METAL_CASE, report=out / name)
            (out / f'metal-{name}.log').write_text(log)
            traces, timing = parse(log)
            refused = 'two-sided foliage lost its smooth lighting' in log
            result['runs'][name] = {'exit': code, 'traces': traces, 'timing': timing, 'refused': refused}
    finally:
        SHADER.write_text(original)
    (out / 'record.json').write_text(json.dumps(result, indent=1) + '\n')
    print(json.dumps({k: (v['exit'], v.get('refused')) for k, v in result['runs'].items()}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['record'])
    parser.add_argument('output', type=Path)
    opts = parser.parse_args()
    record(opts)
