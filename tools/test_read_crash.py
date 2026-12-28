import tempfile
import unittest
from pathlib import Path

from read_crash import file_for, frames

NOTES = """1.2.3, at 1: error c0000005, reading
  Semlz.exe+0x1f0
  somewhere else
What was done before, in seconds since the start:
  1.0 s  click on headerFace
"""


class Test(unittest.TestCase):
    def test_frames_are_found(self):
        found = [(module, address) for _, module, address in frames(NOTES) if module]
        self.assertEqual(found, [("Semlz.exe", 0x1F0)])

    def test_symbols_that_were_put_aside_come_first(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / "semlz").touch()
            self.assertEqual(file_for("semlz", [folder]).name, "semlz")
            (folder / "semlz.debug").touch()
            self.assertEqual(file_for("semlz", [folder]).name, "semlz.debug")
            self.assertIsNone(file_for("other", [folder]))


if __name__ == "__main__":
    unittest.main()
