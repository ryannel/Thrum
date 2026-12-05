"""Exercise the full lossless movie path beyond FFmpeg's expression-depth limit."""
import gzip
import hashlib
from pathlib import Path
import tempfile
import unittest

from package_inspection import encode


class SubmittedMovie(unittest.TestCase):
    def test_irregular_101_and_257_frame_takes(self):
        for count in (101, 257):
            with self.subTest(count=count), tempfile.TemporaryDirectory() as output:
                folder = Path(output)
                rows = []
                elapsed = 413
                for i in range(count):
                    pixels = bytes((i % 256, (i*37) % 256, i // 256, 255)) * 4
                    payload = f'{i:03}.rgba.gz'
                    (folder / payload).write_bytes(gzip.compress(pixels))
                    elapsed += 9 + (i*13) % 19
                    rows.append(dict(payload=payload, elapsed_ms=elapsed,
                                     sha256=hashlib.sha256(pixels).hexdigest()))
                encode(folder, rows, extent=(2, 2))


if __name__ == '__main__':
    unittest.main()
