"""Exact topology checks for the authored terrain level generator."""

import importlib.util
import sys
import unittest
from collections import Counter
from pathlib import Path

from archive_forest_terrain import Sources

SOURCE = Path(__file__).resolve().parents[1] / "examples/v1-game/assets/forest-terrain"
spec = importlib.util.spec_from_file_location("forest_terrain_generator", SOURCE / "generate.py")
terrain = importlib.util.module_from_spec(spec)
sys.path.insert(0, str(SOURCE))
detail_spec = importlib.util.spec_from_file_location("forest_terrain_detail", SOURCE / "detail.py")
detail = importlib.util.module_from_spec(detail_spec)
try:
    spec.loader.exec_module(terrain)
    detail_spec.loader.exec_module(detail)
finally:
    sys.path.remove(str(SOURCE))


class TerrainLevels(unittest.TestCase):
    def test_motion_witness_requires_the_immediate_accepted_frames(self):
        source = Sources.__new__(Sources)
        source.decisions = {
            i: {"terrain": {"selected": [[42, level, valid]]}}
            for i, (level, valid) in enumerate(
                [(1, 1), (0, 0), (0, 1), (0, 1), (1, 0), (1, 1)], start=10)
        }
        source.rows = [{"submission_id": i} for i in source.decisions]
        tile, refine, coarsen = source.witness()
        self.assertEqual((tile, refine["index"], coarsen["index"]), (42, 1, 4))

        # A later rigid image is not evidence that the immediately accepted
        # view restored correspondence or that its visible contour was clean.
        source.rows.pop(2)
        with self.assertRaisesRegex(ValueError, "no tile refined, coarsened"):
            source.witness()

    def test_rock_relief_is_its_periodic_bake(self):
        # The pinned detail product is reproducible from the retained sources.
        self.assertEqual(detail.bake(), detail.DEFAULT.read_bytes())
        self.assertEqual(terrain.DETAIL_PATH, detail.DEFAULT)
        # Opposite edges continue one another, so the world charts meet across repeats.
        for i in (0, 37, 128):
            self.assertAlmostEqual(detail.relief(i, 0), detail.relief(i, detail.SIZE), places=9)
            self.assertAlmostEqual(detail.relief(0, i), detail.relief(detail.SIZE, i), places=9)

    def test_rock_face_wrap_and_slope(self):
        self.assertAlmostEqual(terrain.rock_texel(-0.25, 0.125),
                               terrain.rock_texel(0.75, 1.125))
        self.assertEqual(terrain.rock_detail(30, 20, -14, 0, 0, 0), 0)
        shallow = terrain.rock_detail(30, 20, -14, 1, 0, .32)
        steep = terrain.rock_detail(30, 20, -14, 4, 0, 1.14)
        self.assertGreater(abs(steep), abs(shallow))

    def test_shared_edges_and_pinned_banks(self):
        def bank(x, z, stride):
            return 0 <= x < terrain.TILE and 0 <= z < terrain.TILE and x < 13 < x + stride + 1

        groups = [list(terrain.indices_for(stride, lambda i, j: (i, j), bank))
                  for stride in terrain.STRIDES]
        for stride, indices in zip(terrain.STRIDES, groups, strict=True):
            with self.subTest(stride=stride):
                edges = Counter(tuple(sorted((a, b))) for tri in indices
                                for a, b in zip(tri, (*tri[1:], tri[0])))
                outer = {edge for edge, count in edges.items() if count == 1}
                self.assertEqual(len(outer), 4 * terrain.TILE)
                self.assertTrue(all(terrain.tile_border(*edge) for edge in outer))
                self.assertTrue(all(count in (1, 2) for count in edges.values()))
                double_areas = [(b[1]-a[1])*(c[0]-a[0]) - (c[1]-a[1])*(b[0]-a[0])
                                for a, b, c in indices]
                self.assertTrue(all(area > 0 for area in double_areas))
                self.assertEqual(sum(double_areas), 2 * terrain.TILE ** 2)
                drawn = set(indices)
                # The guaranteed-fine cells in every level all have the 00–11 diagonal.
                for fine in groups[0]:
                    x = min(v[0] for v in fine)
                    z = min(v[1] for v in fine)
                    if bank(x // stride * stride, z // stride * stride, stride):
                        self.assertIn(fine, drawn)
        self.assertGreater(len(groups[0]), len(groups[1]))
        self.assertGreater(len(groups[1]), len(groups[2]))


if __name__ == "__main__":
    unittest.main()
