"""The parts of `paired_timing.py` that need no GPU: a file of shader edits and the table of a walk's parts."""
from pathlib import Path
import re
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import paired_timing  # noqa: E402


class Variants(unittest.TestCase):
    def read(self, text):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'edits.toml'
            path.write_text(text)
            return paired_timing.read_variants(path)

    def test_the_example_in_the_document_edits_shaders_that_exist(self):
        page = (ROOT / 'docs/PAIRED-TIMING.md').read_text()
        example = re.search(r'```toml\n(.*?)```', page, re.S).group(1)
        shaders = [path.read_text() for path in (ROOT / 'crates').rglob('*.wgsl')]
        for name, pairs in self.read(example).items():
            for find, _ in pairs:
                self.assertTrue(any(find in text for text in shaders), f'{name}: {find!r}')

    def test_a_file_that_would_time_nothing_is_refused(self):
        edit = '[[variant.edit]]\nfind = "a"\nreplace = "b"\n'
        self.assertEqual(self.read(f'[[variant]]\nname = "x"\n{edit}'), {'x': [('a', 'b')]})
        for text, why in (('', 'has no'), ('variant = 1 2', 'edits.toml'), (f'[[variant]]\n{edit}', 'a name'),
                          (f'[[variant]]\nname = "stock"\n{edit}', 'a name'),
                          ('[[variant]]\nname = "x"\n', 'needs an'),
                          ('[[variant]]\nname = "x"\n[[variant.edit]]\nfind = "a"\n', 'needs an'),
                          (f'[[variant]]\nname = "x"\n{edit.replace('"a"', '""')}', 'finds nothing')):
            with self.subTest(text), self.assertRaisesRegex(paired_timing.Failure, why):
                self.read(text)


class Parts(unittest.TestCase):
    def test_each_part_of_the_walk_has_its_own_gap(self):
        def record(name, gaps):
            first = [{'frame': frame, 'gpu_ms': 10.0 + frame} for frame in range(191)]
            second = [{'frame': frame, 'gpu_ms': 10.0 + frame + gaps[(frame >= 23) + (frame >= 118)]}
                      for frame in range(191)]
            copy = {'copy': True, 'launch': {'frames': [first, first]}}
            return {'plan': {'versions': [{'name': 'stock'}, {'name': name}]},
                    'launches': [copy, {'copy': False, 'launch': {'frames': [first, second]}}]}

        table = paired_timing.segment_table('river', 191, [record('a', (1, -2, 0)), record('b', (0, 3, 0))])
        rows = [line for line in table.splitlines() if line.startswith('|')]
        self.assertEqual(rows[0], '|  | hold (0-22) | walk (23-117) | look up (118-190) |')
        self.assertEqual(rows[2:], ['| stock | 21.00 | 80.00 | 164.00 |', '| a | +1.00 | -2.00 | +0.00 |',
                                    '| b | +0.00 | +3.00 | +0.00 |'])

    def test_a_walk_without_named_parts_is_given_in_quarters(self):
        self.assertEqual([part[1:] for part in paired_timing.segments('forest', 251)],
                         [(0, 62), (62, 125), (125, 188), (188, 251)])


if __name__ == '__main__':
    unittest.main()
