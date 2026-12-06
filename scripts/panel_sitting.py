"""Run a built-in-panel measurement in the repository's quiet window.

    python3 scripts/panel_sitting.py [--wait 10m] [--record DIR] -- COMMAND...

The quiet window holds every other builder while it drains, so a measurement
that cannot use the panel must not ask for it. This entry point wakes the
display and checks the panel first. It asks for the window only when the local
console is unlocked and exactly one online display is the built-in panel,
active and awake. Once the window opens it checks again, because the display
can change during the drain, and refuses without running COMMAND if the panel
is no longer usable. Either refusal exits 75. Leaving the window releases it.

COMMAND keeps its own checks, such as the live panel witness during recording.
ORCHESTRATE_SCRIPT must name the installed agent_loop.py.
"""
import argparse
import ctypes
import json
import os
from pathlib import Path
import subprocess
import sys
import time

from qualify_mac_m2 import physical_display, save

REFUSED = 75  # EX_TEMPFAIL: nothing ran, so the measurement can be tried again later.


def online_displays():
    panel = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
    ids = (ctypes.c_uint32 * 16)()
    count = ctypes.c_uint32()
    if panel.CGGetOnlineDisplayList(16, ids, ctypes.byref(count)):
        raise RuntimeError('CGGetOnlineDisplayList failed')
    return [physical_display(display) for display in ids[:count.value]]


def panel_state():
    """Wake the display, then report whether the measurement can use the built-in panel."""
    from cloud_cadence_capture import InvalidMeasurement, require_unlocked_panel
    try:
        require_unlocked_panel(wake=True)
        unlocked = True
    except InvalidMeasurement:
        unlocked = False
    online = online_displays()
    builtin = [display for display in online if display['eligible']]
    if not unlocked:
        reason = 'the local console is locked'
    elif len(builtin) != 1:
        reason = 'the built-in panel is not online, active and awake'
    else:
        reason = None
    return {'unix_ns': time.time_ns(), 'console_unlocked': unlocked, 'online': online,
            'eligible': reason is None, 'reason': reason}


def checked(record, phase):
    state = panel_state()
    if record:
        record.mkdir(parents=True, exist_ok=True)
        save(record / f'panel-{phase}.json', state)
    if not state['eligible']:
        print(f'panel_sitting: {phase} refused: {state["reason"]}; nothing measured', file=sys.stderr)
    return state['eligible']


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--wait', default='10m', help='longest drain to allow for the quiet window (default 10m)')
    parser.add_argument('--record', type=Path, help='folder for panel-preflight.json and panel-admission.json')
    parser.add_argument('--inside', action='store_true', help=argparse.SUPPRESS)
    parser.add_argument('command', nargs=argparse.REMAINDER)
    args = parser.parse_args(argv)
    command = args.command[1:] if args.command[:1] == ['--'] else args.command
    if not command:
        parser.error('give the measurement after --')
    record = args.record.resolve() if args.record else None
    if args.inside:
        if not checked(record, 'admission'):
            return REFUSED
        return subprocess.call(command)
    script = os.environ.get('ORCHESTRATE_SCRIPT')
    if not script:
        parser.error('set ORCHESTRATE_SCRIPT to the installed agent_loop.py')
    if not checked(record, 'preflight'):
        return REFUSED
    inside = [sys.executable, str(Path(__file__).resolve()), '--inside']
    if record:
        inside += ['--record', str(record)]
    return subprocess.call([sys.executable, script, 'lock', 'quiet', '--wait', args.wait, '--',
                            *inside, '--', *command])


if __name__ == '__main__':
    sys.exit(main())
