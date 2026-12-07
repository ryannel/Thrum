"""Exercise the walking stand checker without opening a device."""
import copy
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import check_canopy_cost as cost
from prove_vegetation_stand import capture_wind


def timing_arm():
    passes = {name: 100_000 for name in cost.PASSES}
    return {'samples': [{'submission': index, 'frame_ns': 3_000_000,
                         'passes_ns': passes.copy()} for index in range(24)]}


class StandTiming(unittest.TestCase):
    def test_each_sun_pass_must_be_measured_in_every_sample(self):
        valid = timing_arm()
        for target in cost.TARGETS:
            self.assertAlmostEqual(cost.receipt(valid, target)['shadow_ms'], 2.1)
            for name in cost.SUN_PASSES:
                for missing in ('absent', 'null'):
                    with self.subTest(target=target, name=name, missing=missing):
                        invalid = copy.deepcopy(valid)
                        stamps = invalid['samples'][11]['passes_ns']
                        if missing == 'absent':
                            del stamps[name]
                        else:
                            stamps[name] = None
                        with self.assertRaisesRegex(ValueError, name):
                            cost.receipt(invalid, target)

    def test_chrome_quantized_zero_is_not_an_absent_measurement(self):
        arm = timing_arm()
        name = 'synthetic Sun horizon heights'
        arm['samples'][0]['passes_ns'][name] = 0
        self.assertAlmostEqual(cost.receipt(arm, 'chrome-webgpu')['shadow_ms'], 2.1)
        with self.assertRaisesRegex(ValueError, name):
            cost.receipt(arm, 'mac-metal')
        for sample in arm['samples']:
            sample['passes_ns'][name] = 0
        with self.assertRaisesRegex(ValueError, 'quantization obscured a whole pass'):
            cost.receipt(arm, 'chrome-webgpu')


class StandVisual(unittest.TestCase):
    def test_wind_comes_from_the_target_record(self):
        manifest = {'environment': {'THRUM_VEGETATION_WIND': 'still'}}
        runtime = {'wind': 'crosswind'}
        self.assertEqual(capture_wind('mac-metal', manifest, runtime), 'still')
        self.assertEqual(capture_wind('chrome-webgpu', manifest, runtime), 'crosswind')

    def test_rehashed_receipt_cannot_replace_the_other_wind_take(self):
        record = {'revision': 'a' * 40, 'plantings_blake3': 'c' * 64}
        row = {'binary_sha256': 'd' * 64, 'selected': 'cutout', 'takes': {}}
        with TemporaryDirectory() as temp:
            folder = Path(temp)
            for target, root in zip(cost.TARGETS, ('b' * 64, 'e' * 64)):
                row['cooked_root'] = root
                (folder / target).mkdir()
                receipts = {}

                def write(take, receipt):
                    data = json.dumps(receipt).encode()
                    (folder / target / f'{take}-receipt.json').write_bytes(data)
                    row['takes'][take] = cost.sha(data)

                for index, (take, (mode, wind)) in enumerate(cost.TAKES.items()):
                    receipts[take] = {
                        'target': target, 'mode': mode, 'wind': wind, 'complete': True,
                        'source_revision': record['revision'], 'binary_sha256': row['binary_sha256'],
                        'cooked_root': root, 'adapter': 'Apple M3 Max Metal',
                        'records': [{'rgba_sha256': f'{index:064x}'}],
                        'diagnostics': {'drawn': 1, 'draw_path': 'Some(Direct)', 'errors': [],
                                        'cooked_root': root,
                                        'plantings_blake3': record['plantings_blake3'],
                                        'crown_representation': 'cutout'},
                    }
                    write(take, receipts[take])
                cost.visual(folder, target, row, record)
                take = 'fixed-still'
                original = receipts[take]
                path = folder / target / f'{take}-receipt.json'
                path.unlink()
                with self.assertRaises(FileNotFoundError):
                    cost.visual(folder, target, row, record)
                for key, bad in (('crown_representation', 'geometry'), ('crown_representation', None),
                                 ('cooked_root', 'f' * 64)):
                    with self.subTest(target=target, key=key, bad=bad):
                        diagnostic = original['diagnostics'].copy()
                        if bad is None:
                            del diagnostic[key]
                            expected = KeyError
                        else:
                            diagnostic[key] = bad
                            expected = ValueError
                        write(take, original | {'diagnostics': diagnostic})
                        with self.assertRaises(expected):
                            cost.visual(folder, target, row, record)
                write(take, original)
                for take in ('fixed', 'walk'):
                    still, crosswind = f'{take}-still', f'{take}-crosswind'
                    with self.subTest(target=target, take=take):
                        write(crosswind, receipts[still])
                        with self.assertRaisesRegex(ValueError, 'does not match the selected stand'):
                            cost.visual(folder, target, row, record)
                        write(crosswind, receipts[still] | {'wind': 'crosswind'})
                        with self.assertRaisesRegex(ValueError, 'reused captured frames'):
                            cost.visual(folder, target, row, record)
                        write(crosswind, receipts[crosswind])


class StandReservation(unittest.TestCase):
    def test_accepts_split_per_target_reservations_and_refuses_incomplete(self):
        claim = {'work_package': 'VEGETATION WP1', 'lease': True, 'id': 'a' * 32}
        base = {'claim': claim, 'started_unix': 100.0, 'finished_unix': 280.0,
                'takes': list(cost.MEASUREMENT_TAKES)}
        cost.check_reservation(base | {'targets': list(cost.TARGETS)}, targets=cost.TARGETS)
        for target in cost.TARGETS:
            cost.check_reservation(base | {'target': target}, target=target)
        with self.assertRaisesRegex(ValueError, 'quiet reservation'):
            cost.check_reservation(base | {'target': 'mac-metal'}, target='chrome-webgpu')
        with self.assertRaisesRegex(ValueError, 'quiet reservation'):
            cost.check_reservation(base | {'target': 'mac-metal', 'finished_unix': 2000.0},
                                   target='mac-metal')
        with self.assertRaisesRegex(ValueError, 'quiet reservation'):
            cost.check_reservation(base | {'target': 'mac-metal', 'takes': ['cost-off']},
                                   target='mac-metal')


if __name__ == '__main__':
    unittest.main()
