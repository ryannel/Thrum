"""What `scripts/dev_features.py` says of a manifest that turns on too little or too much."""
import unittest

import dev_features


def tree(*rows):
    return dev_features.features_of("".join(f"{crate} v1.0.0 (/a/path)\t{features}\n" for crate, features in rows))


class DevFeatures(unittest.TestCase):
    def faults(self, wanted, given, depended_on=("render", "game"), packages=("render", "game", "tool")):
        return [fault.split(". Otherwise")[0].removeprefix(f"{dev_features.MANIFEST}: ")
                for fault in dev_features.disagreements(tree(*wanted), tree(*given), depended_on, packages)]

    def test_the_same_features_everywhere_are_no_fault(self):
        crates = [("render", "counters,pinned"), ("syn", "full"), ("syn", "full,visit"), ("syn", "full (*)")]
        self.assertEqual(self.faults(crates, reversed(crates)), [])

    def test_a_feature_or_a_crate_that_only_some_builds_have_is_named(self):
        self.assertEqual(self.faults([("render", "counters,pinned")], [("render", "pinned")]),
                         ["turn on counters of render"])
        self.assertEqual(self.faults([("blake3", "std")], []), ["add blake3 v1.0.0 with std"])
        self.assertEqual(self.faults([("render", "")], [("render", "counters")]),
                         ["leave out counters of render, which nothing else turns on"])
        self.assertEqual(len(self.faults([("syn", "full"), ("syn", "full,visit")], [("syn", "full,visit")])), 1)

    def test_a_package_built_one_way_only_may_be_missing(self):
        self.assertEqual(self.faults([("tool", "default,play")], []), [])
        self.assertEqual(self.faults([("game", "")], []), [])
        self.assertEqual(self.faults([("game", "play")], []), ["add game v1.0.0 with play"])


if __name__ == "__main__":
    unittest.main()
