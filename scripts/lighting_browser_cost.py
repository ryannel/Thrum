"""Measure WP1 with the proving ground's capture-off Chrome frame observer."""
import argparse
import json
import os
import platform
import subprocess
from pathlib import Path

import lighting_cost as cost


def measure(args, scene, arm, index):
    exit_scene = scene == 'exit'
    template = args.exit_route if exit_scene else args.web / 'moving-v1.json'
    route = json.loads(template.read_text())
    route['render_extent'] = cost.EXTENT
    route['start']['hold_solar'] = True
    if not exit_scene:
        route.update(keys=[route['keys'][0], dict(route['keys'][0])], cuts=[], checkpoints=[])
        route['start']['solar_hours'] = 12
    route['keys'][-1]['tick'] = 300
    if arm == 'off':
        route['start']['ambient_occlusion'] = 'off'
    name = f'{scene}-{index}-{arm}'
    path = args.output / f'{name}.json'
    path.write_text(json.dumps(route))
    out = args.output / name
    before = os.getloadavg()
    subprocess.run([
        'node', 'scripts/capture_v1_browser.mjs', '--web-root', args.web,
        '--cook', 'target/release/thrum-cook', '--scene', 'exit' if exit_scene else 'day',
        '--route-file', path, '--overlay', 'off', '--control', 'off', '--frame-cost', 'detailed',
        '--gi', 'screen:1' if arm == 'screen' else 'off', '--output', out,
        *(['--assets-source', args.exit_source] if exit_scene else []),
    ], check=True)
    after = os.getloadavg()
    record = json.loads((out / 'runtime.json').read_text())
    frames = [f for f in record['exit_frames'] if f['presented'] and f['gpu_span_ns']
              and route['origin_tick'] + 30 <= f['tick'] <= route['origin_tick'] + 300]
    if record['images'] or not all(f['render_extent'] == cost.EXTENT for f in frames):
        raise ValueError('expected capture off at 720p')
    timings = cost.summary([
        dict(resident=True, frame_gpu_ns=f['gpu_span_ns'],
             pass_gpu_ns={k: v for k, v in f['gpu_pass_ns'].items()
                          if v is not None and k in (cost.GATHER, cost.BOUNCE, cost.FORWARD)})
        for f in frames
    ])
    return dict(scene=scene, arm=arm, load_before=before, load_after=after,
                frames=len(frames), medians_ms=timings, **receipt(out, arm))


def receipt(out, arm):
    report = json.loads((out / 'runtime.json').read_text())['final_report']
    manifest = json.loads((out / 'manifest.json').read_text())
    ao = report['ambient_occlusion']['method']
    gi = report['global_illumination']['method']
    if ao != ('off' if arm == 'off' else 'screen-space') or gi != ('screen' if arm == 'screen' else 'off'):
        raise ValueError(f'{arm} selected {ao} and {gi}')
    return dict(occlusion=ao, bounce=gi, browser=manifest['browser']['product'],
                gpu=manifest['gpu']['gpu']['devices'][0]['deviceString'],
                revision=manifest['source_revision'], route=manifest['route_sha256'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('web', 'exit-source', 'exit-route', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    record = dict(target='chrome-webgpu', commit=cost.git('rev-parse', 'HEAD'),
                  host=platform.platform(), harness='scripts/lighting_browser_cost.py',
                  load_class='shared', extent=cost.EXTENT, capture=False, runs=[])
    for scene in cost.SCENES:
        for index, arm in enumerate(cost.ORDER):
            record['runs'].append(measure(args, scene, arm, index))
            (args.output / 'record.json').write_text(json.dumps(record, indent=1) + '\n')


if __name__ == '__main__':
    main()
