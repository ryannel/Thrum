"""Checks that a panel measurement refuses before the quiet window and again inside it."""
import json
import os
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import panel_sitting

VIRTUAL = {'display_id': 15, 'builtin': False, 'active': True, 'asleep': False, 'eligible': False}
PANEL = {'display_id': 1, 'builtin': True, 'active': True, 'asleep': False, 'eligible': True}
ASLEEP = {'display_id': 1, 'builtin': True, 'active': True, 'asleep': True, 'eligible': False}


def state(*online, unlocked=True):
    with (patch.object(panel_sitting, 'online_displays', return_value=list(online)),
          patch('cloud_cadence_capture.require_unlocked_panel',
                side_effect=None if unlocked else panel_sitting_invalid())):
        return panel_sitting.panel_state()


def panel_sitting_invalid():
    from cloud_cadence_capture import InvalidMeasurement
    return InvalidMeasurement('local console must be unlocked for the built-in panel')


class PanelSittingTests(unittest.TestCase):
    def test_only_one_awake_builtin_panel_is_eligible(self):
        self.assertFalse(state(VIRTUAL)['eligible'])  # WATERS WP11: Screen Sharing's virtual display only
        self.assertFalse(state(ASLEEP)['eligible'])
        self.assertFalse(state(PANEL, unlocked=False)['eligible'])
        self.assertTrue(state(PANEL, VIRTUAL)['eligible'])
        self.assertIn('locked', state(PANEL, unlocked=False)['reason'])

    def test_failed_preflight_never_asks_for_the_quiet_window(self):
        with TemporaryDirectory() as folder:
            folder = Path(folder)
            claimed = folder / 'claimed'
            fake = folder / 'agent_loop.py'
            fake.write_text(f'from pathlib import Path\nPath({str(claimed)!r}).write_text("lock")\n')
            ineligible = {'eligible': False, 'reason': 'the built-in panel is not online, active and awake',
                          'online': [VIRTUAL]}
            with (patch.dict(os.environ, {'ORCHESTRATE_SCRIPT': str(fake)}),
                  patch.object(panel_sitting, 'panel_state', return_value=ineligible)):
                code = panel_sitting.main(['--record', str(folder / 'rec'), '--', 'false'])
            self.assertEqual(code, panel_sitting.REFUSED)
            self.assertFalse(claimed.exists())
            self.assertFalse(json.loads((folder / 'rec/panel-preflight.json').read_text())['eligible'])

    def test_eligible_preflight_asks_for_the_window_and_rechecks_inside_it(self):
        with (patch.dict(os.environ, {'ORCHESTRATE_SCRIPT': '/x/agent_loop.py'}),
              patch.object(panel_sitting, 'panel_state', return_value={'eligible': True, 'reason': None}),
              patch.object(panel_sitting.subprocess, 'call', return_value=0) as call):
            self.assertEqual(panel_sitting.main(['--wait', '5m', '--', 'measure', 'apple-tile']), 0)
        argv = call.call_args.args[0]
        self.assertEqual(argv[1:6], ['/x/agent_loop.py', 'lock', 'quiet', '--wait', '5m'])
        inner = argv[argv.index('--') + 1:]
        self.assertEqual(inner[1], str(Path(panel_sitting.__file__).resolve()))
        self.assertEqual(inner[2], '--inside')
        self.assertEqual(inner[-3:], ['--', 'measure', 'apple-tile'])

    def test_panel_lost_during_the_drain_refuses_without_measuring(self):
        with TemporaryDirectory() as folder:
            with (patch.object(panel_sitting, 'panel_state',
                               return_value={'eligible': False, 'reason': 'the local console is locked'}),
                  patch.object(panel_sitting.subprocess, 'call') as call):
                code = panel_sitting.main(['--inside', '--record', folder, '--', 'measure'])
            self.assertEqual(code, panel_sitting.REFUSED)
            call.assert_not_called()
            self.assertTrue((Path(folder) / 'panel-admission.json').is_file())

    def test_panel_still_usable_inside_runs_the_measurement_with_its_own_checks(self):
        with (patch.object(panel_sitting, 'panel_state', return_value={'eligible': True, 'reason': None}),
              patch.object(panel_sitting.subprocess, 'call', return_value=3) as call):
            self.assertEqual(panel_sitting.main(['--inside', '--', 'measure', '--recipe', 'portable']), 3)
        call.assert_called_once_with(['measure', '--recipe', 'portable'])

    def test_missing_orchestrate_script_stops_before_waking_the_display(self):
        with (patch.dict(os.environ, {}, clear=True),
              patch.object(panel_sitting, 'panel_state') as probe,
              patch.object(sys, 'stderr'),
              self.assertRaises(SystemExit)):
            panel_sitting.main(['--', 'measure'])
        probe.assert_not_called()


if __name__ == '__main__':
    unittest.main()
