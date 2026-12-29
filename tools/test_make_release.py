import tempfile
import unittest
from pathlib import Path

from make_installer import version
from make_release import ROOT, ffmpeg, notes, sums_of


class VersionTest(unittest.TestCase):
    def test_both_halves_name_the_same_one(self):
        cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn(f'version = "{version()}"\n', cargo)


class MakeReleaseTest(unittest.TestCase):
    def test_the_sums_are_what_the_application_reads(self):
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / "b.txt").write_bytes(b"b")
            (Path(folder) / "a.txt").write_bytes(b"a")
            lines = sums_of(Path(folder)).splitlines()
        self.assertEqual([line.split("  ")[1] for line in lines], ["a.txt", "b.txt"])
        self.assertEqual(lines[0].split("  ")[0], "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb")

    def test_the_sources_of_ffmpeg_and_the_version_are_found(self):
        self.assertRegex(ffmpeg()[0], r"^\d+\.\d+(\.\d+)?$")
        self.assertIn(f"-{version()}-windows-x86_64-setup.exe", notes(Path("nowhere")))

    def test_only_what_was_built_is_offered(self):
        with tempfile.TemporaryDirectory() as folder:
            built = Path(folder)
            self.assertNotIn("macOS", notes(built))
            (built / "macos").mkdir()
            self.assertIn(f"-{version()}-macos-arm64.dmg", notes(built))


if __name__ == "__main__":
    unittest.main()
