import unittest
from pathlib import Path

from qt_parts import is_unused


class QtPartsTest(unittest.TestCase):
    def test_only_styles_that_are_never_shown_go(self):
        for name in ["qml/QtQuick/Controls/Material/Button.qml", "qml/QtQuick/NativeStyle",
                     "Qt6QuickControls2FusionStyleImpl.dll", "lib/libQt6QuickControls2Imagine.so.6"]:
            self.assertTrue(is_unused(Path(name)), name)
        for name in ["qml/QtQuick/Controls/Basic/Button.qml", "qml/QtQuick/Controls/impl/qmldir",
                     "qml/QtQuick/Controls/qmldir", "Qt6QuickControls2Basic.dll", "Qt6QuickControls2.dll",
                     "qml/QtQuick/Dialogs/quickimpl/qml/+Fusion/FileDialog.qml", "platforms/qwindows.dll"]:
            self.assertFalse(is_unused(Path(name)), name)


if __name__ == "__main__":
    unittest.main()
