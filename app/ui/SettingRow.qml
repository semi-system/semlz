import QtQuick

// One choice: what it is on the left, how it stands on the right.
Rectangle {
    id: row

    property string title
    property string detail
    default property alias control: slot.data

    width: parent?.width ?? 0
    height: Math.max(54, words.height + 24)
    radius: 11
    color: Theme.sidebar
    border { width: 1; color: Theme.line }

    Column {
        id: words
        anchors { left: parent.left; leftMargin: 18; right: slot.left; rightMargin: 16; verticalCenter: parent.verticalCenter }
        spacing: 3

        Text {
            width: parent.width
            text: row.title
            wrapMode: Text.Wrap
            color: Theme.text
            font.pixelSize: 15
        }
        Text {
            visible: text !== ""
            width: parent.width
            text: row.detail
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.dim
            font.pixelSize: 13
        }
    }
    Item {
        id: slot
        anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
        width: childrenRect.width
        height: childrenRect.height
    }
}
