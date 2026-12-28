import QtQuick

// Something for everyone in the conversation, in the middle of it: what, details below, and what can be done.
Item {
    id: card

    // Drawn above, or an emoji instead.
    property string icon
    property string emoji
    property string title
    property string detail
    // Without one, there is no button.
    property string action
    property real room: 360
    signal actionChosen()

    implicitWidth: Math.min(room, 360)
    implicitHeight: lines.height
    width: implicitWidth
    height: implicitHeight

    Column {
        id: lines
        width: parent.width
        topPadding: 8
        bottomPadding: 6
        spacing: 6

        Text {
            visible: card.emoji !== ""
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: card.emoji
            font.pixelSize: 34
        }
        Icon {
            visible: card.icon !== "" && card.emoji === ""
            anchors.horizontalCenter: parent.horizontalCenter
            name: card.icon
            size: 30
        }
        Text {
            objectName: "bannerTitle"
            width: parent.width
            topPadding: 4
            horizontalAlignment: Text.AlignHCenter
            text: card.title
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.text
            font { pixelSize: 16; weight: Font.DemiBold }
        }
        Text {
            objectName: "bannerDetail"
            visible: text !== ""
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: card.detail
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.dim
            font.pixelSize: 14
        }
        Item {
            visible: card.action !== ""
            width: parent.width
            height: 44
            ActionButton {
                objectName: "bannerAction"
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                implicitHeight: 38
                text: card.action
                background: Rectangle {
                    radius: 9
                    color: Theme.selected
                    border { width: parent.visualFocus ? 2 : 0; color: Theme.accent }
                    opacity: parent.down ? 0.75 : parent.hovered ? 0.9 : 1
                }
                onClicked: card.actionChosen()
            }
        }
    }
}
