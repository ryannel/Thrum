"""Replay a player journey through the SDK example's fixed Metal or WebGPU host."""
import json
import math
import os
from pathlib import Path
import signal
import subprocess
import sys
import time

from play_catalog import ROOT, cargo_environment


# Per-game settings stay the same as in play. The movie clock is always 60 ticks/second.
GAMES = {'sdk.bay': ('bodies-sdk', 'Bay(follow_ticks: 186)', 60),
         'sdk.gap': ('horde-sweep', 'Close(bodies: 2400)', 30),
         'sdk.ember': ('night-street', None, 30)}


def replay(job):
    example, scene, hz = GAMES[job.passage]
    frames = job.seconds * job.fps + 1
    step = 60 // job.fps
    cues = {}
    if job.passage == 'sdk.bay':
        # Return after the strike to push the ball into the settled crates.
        for tick, key, down in [(12, 'D', True), (162, 'D', False), (180, 'A', True), (300, 'A', False),
                                (456, 'D', True), (570, 'D', False), (720, 'A', True), (792, 'A', False),
                                (972, 'D', True), (1092, 'D', False)]:
            if tick < frames*step:
                cues[str(tick // step)] = [{'key': [key, down]}]
    return dict(passage=job.passage, example=example, scene=scene, hz=hz, frames=frames, cues=cues,
                extent=[2560, 1440] if job.full else [960, 540], step=step)


def metal(directory, plan, args, game, env):
    capture = directory / 'capture.json'
    skips = {str(f): plan['step']-1 for f in range(1, plan['frames'])}
    capture.write_text(json.dumps(dict(cues=plan['cues'], frames=plan['frames'], skipped_fixed_intervals=skips)))
    size = 'x'.join(map(str, plan['extent']))
    subprocess.run([*args, '--capture-fixed', directory, '--shot-size', size, '--capture-plan', capture],
                   cwd=game, env=env, check=True)
    data = json.loads((directory / 'frames.json').read_text())
    if (data['mode'] != 'fixed' or data['tap_omissions'] or data['discards'] or data['dropped']
            or any(image['file'] != f'{i:04d}.png' for i, image in enumerate(data['pictures']))):
        raise ValueError('incomplete fixed Metal capture')
    subprocess.run(['ffmpeg', '-v', 'error', '-nostdin', '-y', '-threads', '2', '-start_number', '0',
                    '-i', directory / '%04d.png', '-pix_fmt', 'rgba', '-threads', '2',
                    '-f', 'rawvideo', directory / 'passage.rgba'], check=True)
    return data


def chrome(directory, args, game, env):
    log = directory / 'command.log'
    with log.open('w') as stream:
        server = subprocess.Popen([*args, '--web'], cwd=game, env=env, stdout=stream,
                                  stderr=subprocess.STDOUT, start_new_session=True)
        try:
            deadline = time.monotonic() + 600
            while server.poll() is None and time.monotonic() < deadline:
                urls = [s.split('=', 1)[1] for s in log.read_text().splitlines()
                        if s.startswith('THRUM_GAME_URL=http://127.0.0.1:')]
                if urls:
                    break
                time.sleep(0.5)
            else:
                raise RuntimeError(f'SDK web server did not start\n{log.read_text()[-1500:]}')
            subprocess.run(['node', '--no-concurrent-sparkplug', ROOT / 'scripts/game_sdk_chrome.mjs',
                            urls[-1], directory, 'player-battery', directory / 'profile'], check=True)
            return json.loads((directory / 'frames.json').read_text())
        finally:
            if server.poll() is None:
                os.killpg(server.pid, signal.SIGINT)
                server.wait(timeout=15)


def receipt(data, plan, target):
    frames = []
    for i, (image, world) in enumerate(zip(data['pictures'], data['world'], strict=True)):
        if image['tick'] != world['commit_tick']:
            raise ValueError(f'picture and world disagree at frame {i}')
        frames.append(dict(tick=i*plan['step'], source_tick=image['tick'], submission=image['submission'],
                           observed_seconds=image['observed_seconds'], alpha=image['alpha'],
                           game_tick=world['game_tick'], timeline=world['timeline'], pose=world['pose'],
                           view=world['view'], scene=world['scene_type'], text=world['ui_text']))
    return dict(replay=plan, commit=plan['commit'], extent=data['extent'], target=target, inputs=data['inputs'],
                device=data['device'], browser=data.get('browser'), frames=frames)


def check(data, job, commit):
    """Keep the original game clock. Metal opens at one 16,666,667 ns interval."""
    plan = replay(job) | {'commit': commit}
    rule = plan['scene'].split('(')[0] if plan['scene'] else 'Street'
    scene = plan['example'].replace('-', '_') + '::rules::' + rule
    expected = [dict(frame=int(n), key=key, down=down)
                for n, events in plan['cues'].items() for key, down in (e['key'] for e in events)]
    if (data.get('replay') != plan or data['target'] != job.target or data['extent'] != plan['extent']
            or data['commit'] != commit or data['inputs'] != expected or not data['device']
            or bool(data['browser']) != (job.target == 'chrome') or len(data['frames']) != plan['frames']):
        raise ValueError(f'wrong SDK replay, host or input for {job.passage}')
    for i, frame in enumerate(data['frames']):
        if frame['scene'] != scene:
            raise ValueError(f'wrong SDK scene at {job.passage} frame {i}')
        tick = i * plan['step']
        ns = (tick + 1) * 16_666_667
        source, phase = divmod(ns * plan['hz'], 1_000_000_000)
        if (frame['tick'] != tick or frame['source_tick'] != source or frame['game_tick'] != source
                or frame['submission'] != i or frame['timeline'] != 0
                or not math.isclose(frame['observed_seconds'], ns / 1e9, abs_tol=1e-8, rel_tol=0)
                or not math.isclose(frame['alpha'], phase / 1e9, abs_tol=1e-5, rel_tol=0)):
            raise ValueError(f'wrong SDK clock at {job.passage} frame {i}')


def compare(metal, chrome):
    """Only align images from the same world pose, committed tick, HUD and view."""
    def close(a, b):
        if a is None or b is None:
            return a is b
        return len(a) == len(b) and all(math.isclose(x, y, abs_tol=1e-4) for x, y in zip(a, b))
    if metal['replay'] != chrome['replay'] or metal['inputs'] != chrome['inputs']:
        raise ValueError('SDK controls or input differ across devices')
    for a, b in zip(metal['frames'], chrome['frames'], strict=True):
        if (any(a[k] != b[k] for k in ('tick', 'source_tick', 'game_tick', 'timeline', 'scene', 'text'))
                or not close(a['pose'], b['pose']) or not close(a['view'], b['view'])):
            raise ValueError(f"SDK world or camera differs at {metal['replay']['passage']} tick {a['tick']}")


def record(directory, target):
    plan = json.loads((directory / 'replay.json').read_text())
    example, scene, _ = GAMES[plan['passage']]
    game = ROOT / 'examples' / example
    args = ['cargo', 'play'] + (['--scene', scene] if scene else [])
    env = cargo_environment()
    if target == 'metal':
        data = metal(directory, plan, args, game, env)
        report = directory / 'fixed.json'
    elif target == 'chrome':
        data = chrome(directory, args, game, env)
        report = directory / 'run.json'
    else:
        raise ValueError(f'unknown SDK host {target}')
    report.write_text(json.dumps(receipt(data, plan, target)))


if __name__ == '__main__':
    record(Path(sys.argv[1]), sys.argv[2])
