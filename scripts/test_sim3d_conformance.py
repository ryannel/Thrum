"""Regression checks for 3D cost reporting."""

from copy import deepcopy
from unittest import TestCase
from unittest.mock import patch

from sim3d_conformance import ROOT, costs, load_cost_record, report_cost_rows, sim2d_costs


class Costs(TestCase):
    def test_requires_both_retained_repeats_before_building(self):
        for target in ("mac-metal", "chrome-webgpu"):
            path = ROOT / f"tests/fixtures/sim-2d/costs-{target}.json"
            record = load_cost_record(path)
            for repeats in ((1,), (2,), (1, 1), (1, 2, 2)):
                with self.subTest(target=target, repeats=repeats):
                    damaged = deepcopy(record)
                    damaged["runs"] = [damaged["runs"][repeat - 1] for repeat in repeats]
                    with patch("sim3d_conformance.load_cost_record", return_value=damaged), \
                            patch("sim3d_conformance.build") as build:
                        with self.assertRaisesRegex(ValueError, "SIM-2D repeats 1 and 2 exactly once"):
                            costs(target, None)
                        build.assert_not_called()
            _, figures = sim2d_costs(target)
            for rows in figures.values():
                self.assertEqual([row["repeat"] for row in rows], [1, 2])

    def test_mesh_growth_compares_successive_sizes_independent_of_row_order(self):
        rock = {"kind": "mesh_piece", "ground": "rock", "vertices": 120,
                "triangles": 224, "ms": 1}
        hill = {"kind": "mesh_piece", "ground": "hill", "vertices": 4_000,
                "triangles": 8_192, "ms": 20}
        terrain = {"kind": "mesh_piece", "ground": "terrain", "vertices": 32_000,
                   "triangles": 61_664, "ms": 180}
        report_cost_rows([terrain, rock, hill], {}, {})
        self.assertEqual(rock["tripwires"], {})
        self.assertEqual(hill["tripwires"], {})
        self.assertEqual(hill["growth_from_smaller_workload"]["ground"], "rock")
        self.assertEqual(terrain["growth_from_smaller_workload"], {
            "ground": "hill", "time_ratio": 9, "vertices": 8, "triangles": 61_664 / 8_192,
        })
        self.assertEqual(terrain["tripwires"], {"time_outgrew_work": 9})
