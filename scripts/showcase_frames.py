"""Observe the capture-off showcase on the Mac and in Chrome."""

import ctypes
import json
import signal
import subprocess
import time
from bisect import bisect_left, bisect_right

from apple_governor_proof import awake_display
from t2_load import LoadRecord

MAC_ROUTE_TIMEOUT = 90
MAC_HIDDEN_STALL_SECONDS = 5
CHROME_HITCH_MS = 25


class MacWindowInterrupted(ValueError):
    """The host stopped delivering frames while its window was offscreen."""


def mac_window_offscreen(output):
    """Look up only the launched host's window ID, without requesting capture access."""
    try:
        window_id = int((output / 'window-id').read_text())
    except (OSError, ValueError):
        return False
    frameworks = '/System/Library/Frameworks'
    core = ctypes.CDLL(f'{frameworks}/CoreFoundation.framework/CoreFoundation')
    graphics = ctypes.CDLL(f'{frameworks}/CoreGraphics.framework/CoreGraphics')
    listed_windows = graphics.CGWindowListCreate
    listed_windows.argtypes = [ctypes.c_uint32, ctypes.c_uint32]
    listed_windows.restype = ctypes.c_void_p
    core.CFArrayGetCount.argtypes = [ctypes.c_void_p]
    core.CFArrayGetCount.restype = ctypes.c_long
    core.CFArrayGetValueAtIndex.argtypes = [ctypes.c_void_p, ctypes.c_long]
    core.CFArrayGetValueAtIndex.restype = ctypes.c_void_p
    core.CFRelease.argtypes = [ctypes.c_void_p]
    core.CFRelease.restype = None

    def contains(option):
        ids = listed_windows(option, 0)
        if ids is None:  # No WindowServer session. Do not infer the window's state.
            return None
        try:
            return any(core.CFArrayGetValueAtIndex(ids, index) == window_id
                       for index in range(core.CFArrayGetCount(ids)))
        finally:
            core.CFRelease(ids)

    all_windows, onscreen_only = 0, 1
    return contains(onscreen_only) is False and contains(all_windows) is True


def wait_for_first_present(process, output, launched):
    frames = output / 'frames.jsonl'
    deadline = time.monotonic() + 30
    previous = 0.0
    while process.poll() is None and time.monotonic() < deadline:
        elapsed = time.monotonic() - launched
        if frames.is_file():
            lines = frames.read_text().split('\n')[:-1]
            first = next((row for row in map(json.loads, lines) if row['presented']), None)
            if first:
                return {'label': 'process launch to observed first exit-scene present call',
                        'scope': 'polling bracket for the host present call',
                        'lower_ms': previous * 1000, 'upper_ms': elapsed * 1000,
                        'submission': first['submission']}
        previous = elapsed
        time.sleep(0.025)
    raise ValueError(f'the Mac exit scene did not present; see {output / "game.log"}')


def wait_for_route_record(process, output, first, last, *, detect_offscreen=False):
    """Observe the end of the route and completion of every in-route present's timing sample."""
    deadline = time.monotonic() + MAC_ROUTE_TIMEOUT
    next_window_probe = time.monotonic() + MAC_HIDDEN_STALL_SECONDS
    last_tick = None
    pending = set()
    end_present_media = None
    with (output / 'frames.jsonl').open('rb') as stream:
        while process.poll() is None and time.monotonic() < deadline:
            position = stream.tell()
            line = stream.readline()
            if not line.endswith(b'\n'):
                stream.seek(position)
                if detect_offscreen and time.monotonic() >= next_window_probe:
                    next_window_probe = time.monotonic() + 1
                    if mac_window_offscreen(output):
                        raise MacWindowInterrupted(f'{output}: WindowServer listed the route window offscreen; '
                                                   f'frame delivery stopped at tick {last_tick} of {last}')
                time.sleep(0.025)
                continue
            row = json.loads(line)
            next_window_probe = time.monotonic() + MAC_HIDDEN_STALL_SECONDS
            last_tick = row['world_tick']
            if row['presented']:
                if first <= row['world_tick'] <= last:
                    pending.add(row['submission'])
                if end_present_media is None and row['world_tick'] > last:
                    end_present_media = row['present_media']
            pending.difference_update(sample['submission'] for sample in row['governor']['samples'])
            if end_present_media is not None and not pending:
                callbacks = read_flushed_rows(output / 'display.jsonl')
                if callbacks and callbacks[-1]['target'] >= end_present_media:
                    return
    raise ValueError(f'Mac exit window did not finish the route and its timing record; see {output / "game.log"}')


def mac_row_window(output, binary, env, route):
    """Restart a conformance row once after a confirmed display interruption."""
    try:
        return mac_window(output, binary, env, route, day=False, detect_offscreen=True)
    except MacWindowInterrupted as error:
        interrupted = output.with_name(output.name + '-interrupted')
        output.rename(interrupted)
        print(f'{error}; retained in {interrupted}; retrying the complete flythrough once', flush=True)
    return mac_window(output, binary, env, route, day=False, detect_offscreen=True)


def read_flushed_rows(path):
    with path.open('rb') as stream:
        return [json.loads(line) for line in stream if line.endswith(b'\n')]


def mac_window(output, binary, env, route, *, day, detect_offscreen=False):
    import background_launch

    with background_launch.virtual_display(env) as (launch, _):
        record = capture_mac_window(output, binary, launch, route, day=day,
                                    detect_offscreen=detect_offscreen)
        return {**record, **background_launch.display_metadata(launch)}


def capture_mac_window(output, binary, env, route, *, day, detect_offscreen):
    output.mkdir()
    display = output / 'display'
    display.mkdir()
    authored = json.loads(route.read_text())
    admitted = output / 'route.json'
    # The actual window uses its native backing extent. Camera, world clock,
    # cooked publication and route ticks come from the authored route.
    admitted.write_text(json.dumps(dict(authored, render_extent=[1920, 1080])) + '\n')
    parameters = output / 'parameters.json'
    parameters.write_text('{"world.paused": true}\n')
    first = authored['origin_tick']
    last = first + authored['keys'][-1]['tick']
    launch = dict(env, THRUM_GOVERNOR_ROUTE=str(admitted), THRUM_SHOWCASE_ROUTE_START_PAUSED='1',
                  THRUM_PARAMS=str(parameters), THRUM_GOVERNOR_RECORD='observed',
                  THRUM_MAC_TRANSITION=str(output), THRUM_MAC_TRANSITION_ARM='route',
                  THRUM_SHOWCASE_CONTENT_REPORT=str(output / 'drawn.json'),
                  THRUM_MAC_EDR_PROOF=str(display), THRUM_REPORT='1', THRUM_MAC_FRAME_RATE='60',
                  # The display proof expects a host quota. Keep its watchdog beyond the
                  # launcher's deadline and let the observed route end determine when to stop.
                  THRUM_V1_FRAMES=str(120 * (MAC_ROUTE_TIMEOUT + 30)))
    if day:
        launch['THRUM_MAC_SOLAR_SWEEP'] = json.dumps([[first, last], [0, 24]])
    with awake_display(), (output / 'game.log').open('w') as log:
        load = LoadRecord(output)
        try:
            launched = time.monotonic()
            with subprocess.Popen([binary], env=launch, stdout=log, stderr=subprocess.STDOUT) as process:
                try:
                    startup = wait_for_first_present(process, output, launched)
                    resume = parameters.with_suffix('.partial')
                    resume.write_text('{"world.paused": false}\n')
                    resume.replace(parameters)
                    # A present quota would stop early on a fast run or time out on a loaded one.
                    # The append-only receipts are flushed by the host before this observer stops it.
                    wait_for_route_record(process, output, first, last, detect_offscreen=detect_offscreen)
                    process.terminate()
                    if process.wait(timeout=10) != -signal.SIGTERM:
                        raise ValueError(f'Mac exit window failed after the route; see {output / "game.log"}')
                finally:
                    if process.poll() is None:
                        process.kill()
        finally:
            observed_load = load.finish()
            (output / 'load.json').write_text(json.dumps(observed_load, indent=2) + '\n')
    return mac_record(output, first, last, day, startup, observed_load)


def note_deadline_crossings(frames, misses):
    """Join host-clock stages to every crossed deadline, independent of callback sequence."""
    deadlines = [miss['target_media'] for miss in misses]
    for frame in frames:
        for stage, start, finish in frame['work']:
            first = bisect_right(deadlines, start)
            last = bisect_right(deadlines, finish)
            for index in range(first, last):
                misses[index]['work_crossing_deadline'].append({
                    'stage': stage, 'sequence': frame['sequence'], 'submission': frame['submission'],
                    'start_media': start, 'end_media': finish, 'wall_ms': (finish - start) * 1000,
                })
    for miss in misses:
        if miss['work_crossing_deadline']:
            miss['investigation'] = 'render-owner wall-time work crossed the deadline'
            miss['attribution'] = 'unresolved under load'


def mac_opportunities(frames, callbacks, presents, samples, first, last, day):
    times = [row['present_media'] for row in presents]
    if any(right <= left for left, right in zip(times, times[1:])):
        raise ValueError('Mac present-call times must increase')
    # Include the gaps that straddle the route, including ticks with no presents.
    start_present = next(row for row in reversed(presents) if row['world_tick'] < first)
    end_present = next(row for row in presents if row['world_tick'] > last)
    start_media, end_media = start_present['present_media'], end_present['present_media']
    by_sequence = {row['sequence']: row for row in frames}
    period = 1 / 60
    misses = []
    timeline = []
    for previous, current in zip(callbacks, callbacks[1:]):
        start, target = previous['target'], current['target']
        if target <= start:
            raise ValueError('Mac display-link targets must increase')
        if target <= start_media or start >= end_media:
            continue
        interval = current['media'] - previous['media']
        if interval <= 0:
            raise ValueError('Mac display callbacks must increase')
        # Anchor absent opportunities to the new display-link target.
        opportunities = max(1, int((target - start) / period + 0.5))
        subdivisions = [start, *(target - index * period for index in range(opportunities - 1, 0, -1)),
                        target]
        counted = excess_presents = 0
        for begin, end in zip(subdivisions, subdivisions[1:]):
            if not start_media < end <= end_media:
                continue
            counted += 1
            present_index = bisect_left(times, begin)
            following_index = bisect_left(times, end)
            if present_index != following_index:
                excess_presents += following_index - present_index - 1
                continue
            preceding = presents[following_index - 1]
            following = presents[following_index]
            tick = min(last, max(first, preceding['world_tick']))
            position = {'world_tick': tick, 'route_tick': tick - first}
            if day:
                position['solar_hours'] = 24 * (tick - first) / (last - first)
            misses.append({
                'position': position, 'duration_ms': (following['present_media'] - preceding['present_media']) * 1000,
                'opportunity_ms': (end - begin) * 1000, 'target_media': end, 'callback_interval_ms': interval * 1000,
                'previous_submission': preceding['submission'], 'next_submission': following['submission'],
                'previous_present_media': preceding['present_media'], 'next_present_media': following['present_media'],
                'preceding_callback': previous, 'following_callback': current,
                'nearby_frame_reports': [by_sequence[row['sequence']] for row in (previous, current)
                                         if row['sequence'] in by_sequence],
                'work_crossing_deadline': [], 'previous_sample': samples.get(preceding['submission']),
                'next_sample': samples.get(following['submission']), 'investigation': 'unresolved under load',
                'evidence_read': 'display-link targets, host present calls, render-owner work spans and GPU-complete samples',
            })
        if counted:
            timeline.append({'sequence': previous['sequence'], 'callback_interval_ms': interval * 1000,
                             'opportunities': counted, 'excess_presents': excess_presents})
    if not timeline or callbacks[-1]['target'] < end_media:
        raise ValueError('Mac display-link targets do not cover the end of the measured presents')
    note_deadline_crossings(frames, misses)
    return timeline, misses


def mac_record(output, first, last, day, startup, load):
    frames = read_flushed_rows(output / 'frames.jsonl')
    callbacks = read_flushed_rows(output / 'display.jsonl')
    presents = [row for row in frames if row['presented']]
    samples = {sample['submission']: sample for row in frames for sample in row['governor']['samples']}
    if not presents or presents[0]['world_tick'] >= first or presents[-1]['world_tick'] <= last:
        raise ValueError(f'Mac run did not bracket the measurement window {first} to {last}')
    measured = [row for row in presents if first <= row['world_tick'] <= last]
    if not measured or any(row['submission'] not in samples for row in measured):
        raise ValueError('completed frame samples do not cover the measured presents')
    if any(not samples[row['submission']]['gpu_pass_ns'] for row in measured):
        raise ValueError('a completed frame has no named GPU timings')
    sampled = {row['submission']: samples[row['submission']] for row in measured}
    timeline, misses = mac_opportunities(frames, callbacks, presents, samples, first, last, day)
    prepared = json.loads((output / 'prepared.json').read_text())
    surfaces = read_flushed_rows(output / 'display/frames.jsonl')
    presented_surfaces = {row['format'] for row in surfaces if row.get('presented')}
    display = 'Edr' if presented_surfaces == {'Rgba16Float'} else (
        'Sdr' if presented_surfaces and all(name.startswith(('Bgra8', 'Rgba8'))
                                           for name in presented_surfaces) else None)
    recipe = prepared['recipe'].removeprefix('Ok(').removesuffix(')')
    selections = {'recipe': recipe, 'reconstruction': prepared['reconstruction'], 'display': display,
                  'governor': measured[0]['governor']['state'] is not None,
                  'culling': next(iter(sampled.values()))['culling']}
    if any(sample['culling'] != selections['culling'] for sample in sampled.values()):
        raise ValueError('the culling mode changed during the measured run')
    content_path = output / 'drawn.json'
    content = json.loads(content_path.read_text()) if content_path.is_file() else {}
    return {'selections': selections, 'cooked_root': content.get('cooked_root'),
            'cooked_generation': content.get('generation'),
            'target': 'mac-metal', 'adapter': prepared['adapter'],
            'phase': 'day cycle' if day else 'flythrough', 'capture': 'off', 'startup_proxy': startup,
            'load': load, 'callbacks': timeline, 'misses': misses,
            'first_requested_tick': first, 'last_requested_tick': last,
            'first_measured_tick': measured[0]['world_tick'], 'last_measured_tick': measured[-1]['world_tick'],
            'first_present_after_route': next(row['world_tick'] for row in presents if row['world_tick'] > last),
            'completed_frames': len(sampled), 'frame_timing': 'frames.jsonl'}


def chrome_position(tick, first, last, day):
    tick = min(last, max(first, tick))
    position = {'world_tick': tick, 'route_tick': tick - first}
    if day:
        position['solar_hours'] = 24 * (tick - first) / (last - first)
    return position


def chrome_neighboring_samples(samples, first_tick, last_tick):
    earlier = bisect_left(samples, first_tick, key=lambda row: row['tick'])
    later = bisect_right(samples, last_tick, key=lambda row: row['tick'])
    return samples[max(0, earlier - 1):later + 1]


def chrome_callback_misses(callbacks, samples, first, last, day):
    period_ms = 1000 / 60
    misses = []
    for previous, current in zip(callbacks, callbacks[1:]):
        if current['tick'] < first or previous['tick'] > last:
            continue
        interval = current['raf_ms'] - previous['raf_ms']
        if interval <= 0:
            raise ValueError('Chrome animation timestamps are not increasing')
        if interval < CHROME_HITCH_MS:
            continue
        start = previous['requested_ms']
        expected = start + period_ms
        wake = current['requested_ms']
        driver_end = previous['drain_finished_ms']
        blocking_work = []
        for stage, begin, finish in (
            ('page frame driver', start, previous['returned_ms']),
            ('page work after frame return', previous['returned_ms'], driver_end),
        ):
            blocked = min(finish, wake) - max(begin, expected)
            if blocked > 0:
                blocking_work.append({'stage': stage, 'start_ms': begin, 'end_ms': finish,
                                      'past_callback_budget_ms': blocked})
        remaining_wait = max(0, wake - max(expected, driver_end))
        # At most one normal callback period may pass after the page releases the thread.
        # A longer residual remains unresolved even when the trace locates part of the delay.
        accounted_for = blocking_work and remaining_wait <= period_ms
        misses.append({'kind': 'animation callback interval',
                       'position': chrome_position(current['tick'], first, last, day), 'duration_ms': interval,
                       'preceding_callback': previous, 'following_callback': current,
                       'preceding_driver_ms': driver_end - start,
                       'page_work_past_callback_budget': blocking_work,
                       'remaining_wait_ms': remaining_wait,
                       'available_frame_samples': chrome_neighboring_samples(samples, previous['tick'], current['tick']),
                       'investigation': ('observed page work overran the callback budget'
                                         if accounted_for else 'unresolved under load'),
                       'evidence_read': 'animation-frame timestamps, page driver and post-frame work, available GPU pass samples'})
    return misses


def chrome_present_gaps(callbacks, samples, first, last, day, presented_at_start):
    """Bracket each game present with its frame call on the page clock."""
    gaps = []
    previous_index = None
    count = presented_at_start
    for index, current in enumerate(callbacks):
        presented = current['presented']
        if presented == count:
            continue
        if presented != count + 1:
            raise ValueError('Chrome present counter must advance by one per presenting frame call')
        count = presented
        prior_index, previous_index = previous_index, index
        if prior_index is None:
            continue
        previous = callbacks[prior_index]
        if current['tick'] < first or previous['tick'] > last:
            continue
        duration = current['raf_ms'] - previous['raf_ms']
        lower = current['requested_ms'] - previous['returned_ms']
        upper = current['returned_ms'] - previous['requested_ms']
        if not 0 <= lower <= upper or duration <= 0:
            raise ValueError('Chrome presenting callbacks must have ordered page-clock timestamps')
        if max(duration, upper) < CHROME_HITCH_MS:
            continue
        gaps.append({
            'kind': 'game present gap',
            'position': chrome_position(previous['tick'], first, last, day),
            'end_position': chrome_position(current['tick'], first, last, day),
            'duration_ms': duration,
            'duration_scope': 'animation timestamps of callbacks that called game present',
            'present_call_gap_ms': {'lower': lower, 'upper': upper},
            'preceding_callback': previous, 'following_callback': current,
            'callbacks_without_present': callbacks[prior_index + 1:index],
            'available_frame_samples': chrome_neighboring_samples(samples, previous['tick'], current['tick']),
            'investigation': 'unresolved under load',
            'evidence_read': 'game present counter, page frame-call bounds, intervening callbacks and available GPU pass samples',
        })
    if (previous_index is None or callbacks[previous_index]['tick'] <= last
            or not any(row['tick'] < first and row['presented'] > presented_at_start for row in callbacks)):
        raise ValueError('Chrome game presents do not bracket the measurement window')
    return gaps


def chrome_record(output, wasm_hash, day):
    manifest = json.loads((output / 'manifest.json').read_text())
    runtime = json.loads((output / 'runtime.json').read_text())
    if (manifest.get('instantiated_wasm_sha256') != wasm_hash or not manifest.get('observer_only')
            or not runtime['complete'] or not runtime['startup_proxy']):
        raise ValueError('Chrome did not complete the exit record from this build with capture off')
    route = runtime['effective_route']
    first = route['origin_tick']
    last = first + route['keys'][-1]['tick']
    callbacks = runtime['opportunities']
    if not callbacks[0]['tick'] <= first or callbacks[-1]['tick'] <= last:
        raise ValueError(f'Chrome run did not bracket the measurement window {first} to {last}')
    presented = sorted((row for row in runtime['exit_frames'] if row['presented']),
                       key=lambda row: (row['tick'], row['submission']))
    samples = [row for row in presented if first <= row['tick'] <= last]
    if not samples or not all(row['timing_requested'] for row in samples):
        raise ValueError('Chrome had no completed frames with timestamp queries requested')
    measured = [row for row in callbacks if first <= row['tick'] <= last]
    misses = chrome_callback_misses(callbacks, presented, first, last, day)
    misses.extend(chrome_present_gaps(callbacks, presented, first, last, day,
                                      runtime['initial_report']['presented']))
    misses.sort(key=lambda miss: miss['preceding_callback']['raf_ms'])
    content = runtime.get('exit_cooked', {})
    return {'selections': runtime['exit_selections'], 'cooked_root': content.get('cooked_root'),
            'cooked_generation': content.get('drawn'), 'target': 'chrome-webgpu',
            'phase': 'day cycle' if day else 'flythrough', 'capture': 'off',
            'startup_proxy': runtime['startup_proxy'], 'misses': misses,
            'present_gap_scope': ('page-side queue.present calls; '
                                  'a gap is listed if the callback interval or the upper bound reaches 25 ms'),
            'first_requested_tick': first, 'last_requested_tick': last,
            'first_measured_tick': measured[0]['tick'], 'last_measured_tick': measured[-1]['tick'],
            'completed_frames': len(samples),
            'frames_with_gpu_pass_timing': sum(bool(row['gpu_pass_ns']) for row in samples),
            'load': {'before': manifest['load_before'], 'after': manifest['load_after']},
            'frame_timing': 'runtime.json'}
