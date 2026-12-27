import QtQuick
import QtQuick.Controls.Basic

// A round button with a drawing. Its text says what it does when pointed at.
AbstractButton {
    id: button

    property string drawing
    property real drawingSize: 20
    property color ink: Theme.dim

    implicitWidth: 34
    implicitHeight: 34
    opacity: enabled ? 1 : 0.4
    background: Rectangle {
        radius: width / 2
        color: button.down ? Theme.selected : button.hovered || button.visualFocus ? Theme.hover : "transparent"
        border { width: button.visualFocus ? 2 : 0; color: Theme.accent }
    }
    ToolTip.visible: hovered
    ToolTip.delay: 600
    ToolTip.text: text

    Icon {
        anchors.centerIn: parent
        name: button.drawing
        size: button.drawingSize
        color: button.ink
    }
}
