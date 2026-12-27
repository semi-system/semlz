import json
import shutil
import tempfile
import unittest
from pathlib import Path

from package_credits import ROOT, leave_out, put_credits


class CreditsTest(unittest.TestCase):
    def test_everybody_is_named_in_one_folder(self):
        with tempfile.TemporaryDirectory() as place:
            folder = Path(place, "credits")
            put_credits(folder)
            names = {path.name for path in folder.iterdir()}
            self.assertLessEqual({"LICENSE.txt", "NOTICE.txt", "Qt.txt", "FFmpeg.txt", "Opus.txt", "OpenH264.txt", "Rust-packages.txt"}, names)
            self.assertIn("LESSER GENERAL PUBLIC", (folder / "Qt.txt").read_text(encoding="utf-8"))
            everything = "".join(path.read_text(encoding="utf-8") for path in folder.iterdir())
            for one in json.loads((ROOT / "app/credits/credits.json").read_text(encoding="utf-8"))["libraries"]:
                self.assertIn(f"{one['name']} {one['version']}\n", everything)

    def test_the_folder_of_a_library_holds_only_the_library(self):
        with tempfile.TemporaryDirectory() as place:
            built = Path(place, "opus")
            built.mkdir()
            for name in ("opus.dll", "COPYING", "COPYING.LGPLv2.1", "License.txt"):
                (built / name).touch()
            shutil.copytree(built, Path(place, "package"), ignore=leave_out)
            self.assertEqual([path.name for path in Path(place, "package").iterdir()], ["opus.dll"])


if __name__ == "__main__":
    unittest.main()
