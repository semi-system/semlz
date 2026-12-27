import struct
import tempfile
import unittest
from pathlib import Path

from package_windows import copy_module
from windows_folders import LOADED, describe, folder_of, imports, missing, named_in_manifest


def program(*libraries):
    """The least that Windows would take for a program that needs these."""
    base = 0x1000
    names, table = b"", b""
    start = 20 * (len(libraries) + 1)
    for library in libraries:
        table += struct.pack("<5I", 0, 0, 0, base + start + len(names), 0)
        names += library.encode() + b"\0"
    content = table + bytes(20) + names
    optional = struct.pack("<H", 0x20B) + bytes(110) + struct.pack("<4I", 0, 0, base if libraries else 0, len(content))
    head = b"MZ" + bytes(0x3A) + struct.pack("<I", 0x40)
    head += b"PE\0\0" + struct.pack("<HHIIIHH", 0x8664, 1, 0, 0, 0, len(optional), 0) + optional
    section = b".idata\0\0" + struct.pack("<4I", len(content), base, len(content), len(head) + 40) + bytes(16)
    return head + section + content


class WindowsFoldersTest(unittest.TestCase):
    def package(self, folder, **libraries):
        folder = Path(folder)
        (folder / "Program.exe").write_bytes(program("KERNEL32.dll", "Qt6Core.dll", "avutil-60.dll"))
        for name in named_in_manifest():
            (folder / name).mkdir()
        (folder / "qt/Qt6Core.dll").write_bytes(program("MSVCP140.dll", "api-ms-win-crt-heap-l1-1-0.dll"))
        (folder / "ffmpeg/avutil-60.dll").write_bytes(program())
        (folder / "runtime/msvcp140.dll").write_bytes(program("ntdll.dll"))
        return folder

    def test_libraries_that_are_loaded_later_need_only_windows(self):
        with tempfile.TemporaryDirectory() as folder:
            package = self.package(folder)
            for name in LOADED:
                (package / name).mkdir()
                (package / name / f"{name}.dll").write_bytes(program("KERNEL32.dll"))
            self.assertEqual(missing(package), [])
            (package / "opus/opus.dll").write_bytes(program("VCRUNTIME140.dll"))
            self.assertEqual(missing(package), [f"VCRUNTIME140.dll, for {Path('opus/opus.dll')}"])

    def test_libraries_for_debugging_stay_behind(self):
        with tempfile.TemporaryDirectory() as folder:
            source, target = Path(folder) / "from", Path(folder) / "to"
            source.mkdir()
            for name in ("plugin.dll", "plugind.dll", "round.dll", "qmldir", "plugin.pdb"):
                (source / name).touch()
            copy_module(source, target)
            self.assertEqual(sorted(path.name for path in target.iterdir()), ["plugin.dll", "qmldir", "round.dll"])

    def test_every_library_has_its_folder(self):
        self.assertEqual([folder_of(name) for name in ("Qt6Core.dll", "avcodec-62.dll", "swscale-9.dll", "MSVCP140.dll", "libstdc++-6.dll")],
                         ["qt", "ffmpeg", "ffmpeg", "runtime", "runtime"])

    def test_imports_are_read(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "a.dll"
            path.write_bytes(program("One.dll", "two.DLL"))
            self.assertEqual(imports(path), ["One.dll", "two.DLL"])
            path.write_bytes(program())
            self.assertEqual(imports(path), [])
            path.write_bytes(b"MZ" + bytes(100))
            self.assertRaises(ValueError, imports, path)

    def test_whatever_is_missing_is_named(self):
        with tempfile.TemporaryDirectory() as folder:
            package = self.package(folder)
            self.assertEqual(missing(package), [])
            (package / "runtime/msvcp140.dll").unlink()
            self.assertEqual(missing(package), [f"MSVCP140.dll, for {Path('qt/Qt6Core.dll')}"])
            # Beside the program or in another folder nobody would find it.
            (package / "msvcp140.dll").write_bytes(program())
            self.assertEqual(len(missing(package)), 1)

    def test_each_folder_says_what_it_holds(self):
        with tempfile.TemporaryDirectory() as folder:
            package = self.package(folder)
            describe(package)
            self.assertIn('<file name="Qt6Core.dll"/>', (package / "qt/qt.manifest").read_text())
            self.assertIn('name="runtime" version="1.0.0.0"', (package / "runtime/runtime.manifest").read_text())
            (package / "ffmpeg/avutil-60.dll").unlink()
            self.assertRaises(ValueError, describe, package)  # The program would not start.


if __name__ == "__main__":
    unittest.main()
