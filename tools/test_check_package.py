import tempfile
import unittest
from pathlib import Path

from check_package import unwanted


class UnwantedTest(unittest.TestCase):
    def found(self, *names):
        with tempfile.TemporaryDirectory() as folder:
            for name in names:
                path = Path(folder, name)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.touch()
            return unwanted(Path(folder))

    def test_plain_qt_is_fine(self):
        self.assertEqual(self.found("libQt6Quick.so.6", "qml/QtQuick/qmldir"), [])

    def test_every_browser_engine_is_reported(self):
        for name in ("Qt6WebEngineCore.dll", "lib/libQt6WebEngineQuick.so.6", "libwebkit2gtk-4.1.so",
                     "WebView2Loader.dll", "a/QtWebView.framework/QtWebView", "libcef.so"):
            self.assertEqual(len(self.found("ok.txt", name)), 1, name)

    def test_the_file_of_cisco_stays_outside(self):
        for name in ("openh264-2.7.0-win64.dll", "lib/libopenh264.so.8"):
            self.assertEqual(len(self.found("ok.txt", name)), 1, name)
        self.assertEqual(self.found("credits/OpenH264.txt"), [])

    def test_empty_package_is_an_error(self):
        with self.assertRaises(ValueError):
            self.found()


if __name__ == "__main__":
    unittest.main()
