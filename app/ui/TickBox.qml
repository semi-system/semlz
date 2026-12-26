import QtQuick
import QtQuick.Controls.Basic

CheckBox {
    id: box

    padding: 0
    spacing: 10
    font.pixelSize: 14
    indicator: Rectangle {
        width: 20
        height: 20
        anchors.verticalCenter: parent.verticalCenter
        radius: 6
        color: box.checked ? Theme.accent : "transparent"
        border { width: box.checked ? 0 : 1.5; color: box.visualFocus ? Theme.accent : Theme.dim }

        Icon {
            anchors.centerIn: parent
            visible: box.checked
            name: "tick"
            size: 16
            color: Theme.accentText
        }
    }
    contentItem: Text {
        leftPadding: 30
        text: box.text
        textFormat: Text.PlainText
        verticalAlignment: Text.AlignVCenter
        color: Theme.text
        font: box.font
    }
}
