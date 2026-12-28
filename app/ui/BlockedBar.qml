import QtQuick

// In the place of the field for text, while we refuse the messages of someone.
Rectangle {
    id: bar

    required property string name
    required property bool busy
    signal unblockChosen()

    objectName: "blockedBar"
    height: 72
    color: Theme.card

    Rectangle {
        width: parent.width
        height: 1
        color: Theme.line
    }
    Column {
        anchors { left: parent.left; leftMargin: 20; right: unblock.left; rightMargin: 16; verticalCenter: parent.verticalCenter }
        spacing: 3

        Text {
            objectName: "blockedTitle"
            width: parent.width
            text: Words.of("blocked.here", { name: bar.name })
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 15; weight: Font.DemiBold }
        }
        Text {
            width: parent.width
            text: Words.of("blocked.here.detail")
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
    }
    ActionButton {
        id: unblock
        objectName: "unblockHere"
        anchors { right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
        enabled: !bar.busy
        text: Words.of("person.unblock")
        onClicked: bar.unblockChosen()
    }
}
