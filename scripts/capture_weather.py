#!/usr/bin/env python3
"""Record a weather passage through the two submitted-image taps at matching ticks."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from urllib.parse import parse_qsl

from player_routes import replay
import player_sdk
import river_bend

ROOT = Path(__file__).resolve().parents[1]


def walk_controls(route):
    """Fixed visits use the same public panel edits on both hosts."""
    _, site, *options = route.split('.')
    if site not in ('river', 'sea', 'lake', 'reef') or options not in ([], ['across'], ['across', 'low']):
        raise ValueError(f'unknown shore visit {route}')
    edits = {'walk.across': True} if options else {}
    if 'low' in options:
        edits['walk.height'] = 0.68
    return edits


def scene_command(env, directory, plan, target):
    """Run the same example as the interactive scene, with no window or display lease."""
    env.pop('THRUM_WEATHER_PASSAGE')
    (directory / 'replay.json').write_text(json.dumps(plan))
    if plan['passage'] == river_bend.PASSAGE:
        return [sys.executable, '-B', 'scripts/river_bend.py', 'capture', str(directory), target]
    if plan['passage'] in player_sdk.GAMES:
        return [sys.executable, '-B', 'scripts/player_sdk.py', str(directory), target]
    env['THRUM_SCENE_REPLAY'] = str(directory)
    cache = Path(env.get('CARGO_TARGET_DIR', ROOT / 'target')).resolve() / 'player-scenes' / plan['example']
    if target == 'chrome':
        env['THRUM_WEATHER_PASSAGE'] = plan['passage']
        env['THRUM_SCENE_OUTPUT'] = str(cache / 'browser')
        return ['node', 'scripts/check_water_browser.mjs', '--case', 'passage']
    cargo = ['cargo', 'run', '--locked', '--offline', '--release', '-p']
    store = cache / 'metal' / 'store'
    store.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run([*cargo, 'thrum-cook', '--', 'cook', f"examples/{plan['example']}/assets", str(store)],
                   cwd=ROOT, env=env, check=True)
    env['THRUM_ASSET_STORE'] = str(store)
    variables = {'rain': 'THRUM_WATER_RAIN', 'walk': 'THRUM_WATER_WALK', 'quality': 'THRUM_WATER_QUALITY',
                 'gi': 'THRUM_LIGHTING_GI', 'transmission': 'THRUM_LIGHTING_TRANSMISSION',
                 'bloom': 'THRUM_LIGHTING_BLOOM', 'reflections': 'THRUM_LIGHTING_REFLECTIONS',
                 'journey': 'THRUM_LIGHTING_JOURNEY', 'herd': 'THRUM_HERD', 'skinning': 'THRUM_SKINNING'}
    for key, value in parse_qsl(plan['route'][1:], strict_parsing=True):
        env[variables[key]] = value
    return [*cargo, plan['game'], '--bin', plan['game']]


def record(options):
    target = options.target
    size = (2560, 1440) if options.full else (960, 540)
    count = options.seconds * options.fps + 1
    step = 60 // options.fps
    walk = options.passage.startswith('walk.')
    plan = replay(options) if options.passage.startswith('player.') else None
    if options.passage in player_sdk.GAMES:
        plan = player_sdk.replay(options)
    if options.passage == river_bend.PASSAGE:
        plan = river_bend.replay(options)
    edits = walk_controls(options.passage) if walk else {}
    if (walk or plan) and options.off:
        raise ValueError('shore visits have no weather control arm')
    output = options.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    movie = output / 'weather.mp4'
    commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    changes = subprocess.check_output(['git', 'diff', 'HEAD'], cwd=ROOT)
    # The scene host can also run from a checkout. Mark local comparisons explicitly.
    dirty = bool(subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT))
    with tempfile.TemporaryDirectory(dir=output) as temp:
        directory = Path(temp)
        stream = directory / 'passage.rgba'
        os.mkfifo(stream, 0o600)
        env = dict(os.environ, THRUM_WEATHER_PASSAGE=options.passage,
                   THRUM_WEATHER_WALK_EDITS=json.dumps(edits),
                   THRUM_WATER_CLOUD_CAPTURE='fixed' if options.full else 'scout',
                   THRUM_WEATHER_FRAMES=str(count), THRUM_WEATHER_TICKS=str(step),
                   THRUM_WATER_QUALITY=options.quality, THRUM_WATER_OUTPUT=str(directory),
                   THRUM_WATER_COMMIT=commit, THRUM_REQUIRE_GPU='1')
        env.pop('THRUM_WATER_CLOUD_CONTROL', None)
        env.pop('THRUM_SCENE_REPLAY', None)
        if options.off:
            env['THRUM_WATER_CLOUD_CONTROL'] = '1'
        report = directory / ('fixed.json' if target == 'metal' else 'run.json')
        if plan:
            command = scene_command(env, directory, plan | {'commit': commit}, target)
        elif target == 'metal':
            command = ['cargo', 'test', '--locked', '--offline', '--release', '-p', 'water-scene',
                       '--test', 'it', '--', '--exact', 'clouds_sea_gpu::capture_selected_water_weather']
        else:
            command = ['node', 'scripts/check_water_browser.mjs', '--case', 'passage']
        encode = ['ffmpeg', '-v', 'error', '-nostdin', '-f', 'rawvideo', '-pixel_format', 'rgba',
                  '-video_size', f'{size[0]}x{size[1]}', '-framerate', str(options.fps), '-i', str(stream),
                  '-vf', 'scale=in_range=full:out_range=tv:out_color_matrix=bt709,format=yuv420p',
                  '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709',
                  '-threads', '3', '-c:v', 'libx264', '-crf', '16', '-preset', 'veryfast',
                  '-movflags', '+faststart', str(movie)]
        # Never retain a full raw recording. Stop the encoder even if the
        # producer fails before it opens the other end of the pipe.
        encoder = subprocess.Popen(encode, cwd=ROOT)
        try:
            subprocess.run(command, cwd=ROOT, env=env, check=True)
            if encoder.wait(timeout=90):
                raise RuntimeError('weather encoder failed')
        finally:
            if encoder.poll() is None:
                encoder.kill()
                encoder.wait()
            for item in (report, directory / 'command.log', directory / 'chrome.log'):
                if item.exists():
                    item.replace(output / item.name)
    raw = json.loads((output / report.name).read_text())
    frames = raw['frames']
    if (len(frames) != count or list(size) != raw['extent']
            or any(f['tick'] != index*step or f['submission'] != frames[0]['submission']+index
                   for index, f in enumerate(frames))):
        raise RuntimeError('incomplete or misaligned submission sequence')
    encoded = subprocess.check_output(['ffprobe', '-v', 'error', '-select_streams', 'v:0',
                                       '-show_entries', 'stream=nb_frames', '-of', 'csv=p=0', str(movie)])
    if int(encoded) != len(frames):
        raise RuntimeError('encoded frame count differs from the submitted sequence')
    with movie.open('rb') as source:
        digest = hashlib.file_digest(source, 'sha256').hexdigest()
    receipt = dict(passage=options.passage, quality=options.quality, extent=size,
                   clouds=not options.off and not walk and not plan,
                   target=target, fps=options.fps, frames=count, step=step, commit=commit,
                   dirty=dirty, diff_sha256=hashlib.sha256(changes).hexdigest(),
                   movie=movie.name, sha256=digest, submissions=report.name)
    (output / 'take.json').write_text(json.dumps(receipt, indent=2) + '\n')
    print(json.dumps(receipt), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('passage')
    parser.add_argument('--target', choices=['metal', 'chrome'], required=True)
    parser.add_argument('--seconds', type=int, required=True, help='playback seconds, plus the endpoint')
    parser.add_argument('--fps', type=int, choices=[10, 12, 15, 20, 30, 60], default=30)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--quality', choices=['low', 'medium', 'high', 'ultra'], default='high')
    parser.add_argument('--off', action='store_true', help='omit the cloud contribution')
    parser.add_argument('--full', action='store_true', help='2560 by 1440 instead of 960 by 540')
    options = parser.parse_args()
    if not 0 < options.seconds <= 360:
        parser.error('choose between 1 and 360 seconds')
    record(options)


if __name__ == '__main__':
    main()
