"""Checks that a panel measurement refuses before the quiet window and again inside it."""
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


if __name__ == "__main__":
    unittest.main()
