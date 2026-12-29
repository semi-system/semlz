import json
import tempfile
import unittest
from pathlib import Path

from collect import collect


class CollectTest(unittest.TestCase):
    def test_the_middle_and_the_ends_are_kept(self):
        with tempfile.TemporaryDirectory() as name:
            folder = Path(name)
            for run, ms in enumerate((30, 10, 20)):
                (folder / f"in-1-{run}.json").write_text(json.dumps({"display_hz": 60.0, "startup_ms": ms}))
            # As PowerShell writes it.
            for number, mb in enumerate((7, 9, 8)):
                measured = {"name": "Semlz", "runs": [{"window_ms": 5, "open": {"private_mb": mb}}]}
                (folder / f"Semlz-{number}.json").write_text(json.dumps(measured), encoding="utf-8-sig")
            found = collect(folder)
        self.assertEqual(found["inside"]["hz60"]["figures"]["startup_ms"], {"median": 20, "lowest": 10, "highest": 30})
        self.assertEqual(len(found["inside"]["hz60"]["runs"]), 3)
        self.assertEqual(found["outside"]["semlz"]["figures"]["open"]["private_mb"]["median"], 8)
        self.assertEqual(found["outside"]["semlz"]["name"], "Semlz")


if __name__ == "__main__":
    unittest.main()
