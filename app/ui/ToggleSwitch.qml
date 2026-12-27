import QtQuick
import QtQuick.Controls.Basic

AbstractButton {
    id: toggle

    checkable: true
    implicitWidth: 42
    implicitHeight: 24
    background: Rectangle {
        radius: height / 2
        color: toggle.checked ? Theme.accent : Theme.dark ? "#4a5057" : "#b9c0c8"
        border { width: toggle.visualFocus ? 2 : 0; color: Theme.text }
    }

    Rectangle {
        y: 3
        x: toggle.checked ? toggle.width - width - 3 : 3
        width: 18
        height: 18
        radius: 9
        color: "#ffffff"
        Behavior on x { NumberAnimation { duration: 90 } }
    }
}
