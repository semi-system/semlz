import QtQuick
import QtQuick.Controls.Basic

// A question in the middle of the window. Escape and a click outside answer it with no.
Popup {
    id: question

    property string title
    property string message
    default property alias extra: extraRow.data
    property alias buttons: buttonRow.data

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(440, parent ? parent.width - 40 : 440)
    padding: 24
    modal: true
    focus: true

    Overlay.modal: Rectangle { color: Theme.dark ? "#8c000000" : "#59000000" }
    background: Rectangle {
        radius: 16
        color: Theme.card
        border { width: 1; color: Theme.line }
    }
    contentItem: Column {
        spacing: 16

        Text {
            width: parent.width
            text: question.title
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.text
            font { pixelSize: 18; weight: Font.DemiBold }
        }
        Text {
            visible: text !== ""
            width: parent.width
            text: question.message
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            lineHeight: 1.2
            color: Theme.text
            font.pixelSize: 15
        }
        Item {
            id: extraRow
            width: parent.width
            height: childrenRect.height
            visible: children.length > 0
        }
        Row {
            id: buttonRow
            anchors.right: parent.right
            spacing: 10
        }
    }
}
