import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from linux_folders import add_system, missing, needed, point_to_folders


@unittest.skipUnless(all(shutil.which(tool) for tool in ("cc", "patchelf", "objdump")), "needs a compiler and patchelf")
class LinuxFoldersTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        self.package = self.home / "package"
        for name in ("qt/lib", "qt/plugins/platforms", "elsewhere"):
            (self.package / name).mkdir(parents=True)
        # The program needs Qt, which needs something small that needs something smaller.
        self.library("libsmaller.so.0", self.home, "int smaller(void) { return 7; }")
        self.library("libsmall.so.0", self.home, "int smaller(void); int small(void) { return smaller(); }", self.home / "libsmaller.so.0")
        self.library("libQt.so.6", self.package / "qt/lib", "int small(void); int qt(void) { return small(); }", self.home / "libsmall.so.0")
        self.build(self.package / "program", "int qt(void); int main(void) { return qt(); }", self.package / "qt/lib/libQt.so.6")

    def build(self, target, code, *more):
        subprocess.run(["cc", "-x", "c", "-", "-o", target, "-x", "none", *more, f"-Wl,-rpath-link,{self.home}"], input=code, text=True, check=True)

    def library(self, name, folder, code, *more):
        self.build(folder / name, code, *more, "-shared", "-fPIC", f"-Wl,-soname,{name}")

    def test_what_is_missing_is_taken_along_and_found(self):
        self.assertEqual(missing(self.package), ["libsmall.so.0, for qt/lib/libQt.so.6"])
        add_system(self.package, lambda name: self.home / name)
        self.assertEqual(missing(self.package), [])
        self.assertEqual(sorted(path.name for path in (self.package / "system").iterdir()), ["libsmall.so.0", "libsmaller.so.0"])
        point_to_folders(self.package)
        for path in self.home.glob("*.so.0"):
            path.unlink()
        moved = self.package.rename(self.home / "moved somewhere else")
        self.assertEqual(subprocess.run([moved / "program"], env={}).returncode, 7)

    def test_nothing_is_packed_if_this_computer_lacks_something(self):
        self.assertRaises(FileNotFoundError, add_system, self.package, lambda name: None)

    def test_the_c_library_stays_outside(self):
        self.assertIn("libc.so.6", needed(self.package / "program"))


if __name__ == "__main__":
    unittest.main()
