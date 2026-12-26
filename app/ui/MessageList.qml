import QtQuick
import QtQuick.Controls.Basic

// Row 0 is the newest message and sits at the bottom.
ListView {
    id: list
    objectName: "messageList"

    readonly property real toOldest: contentY - originY
    readonly property real toNewest: originY + contentHeight - contentY - height

    verticalLayoutDirection: ListView.BottomToTop
    clip: true
    reuseItems: true
    spacing: 4
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}

    // Keeps at least a screenful loaded beyond both edges.
    function loadAtEdges() {
        if (toOldest < height)
            model?.loadOlder();
        if (toNewest < height)
            model?.loadNewer();
    }
    onToOldestChanged: loadAtEdges()
    onToNewestChanged: loadAtEdges()
    Connections {
        target: list.model
        // An edge reached during a load was ignored, so look again.
        function onLoadingChanged() { Qt.callLater(list.loadAtEdges) }
    }

    delegate: Item {
        id: row

        required property string body
        required property string senderName
        required property string time
        required property bool outgoing
        required property bool supported

        width: ListView.view.width
        height: bubble.height

        Rectangle {
            id: bubble

            readonly property real room: row.width * 0.72 - 24
            readonly property real wanted: Math.max(sender.visible ? sender.implicitWidth : 0, bodyText.implicitWidth, timeText.implicitWidth)

            width: Math.min(wanted, room) + 24
            height: content.height + 14
            radius: 10
            color: row.outgoing ? Theme.outgoing : Theme.incoming
            x: row.outgoing ? row.width - width - 16 : 16

            Column {
                id: content
                x: 12
                y: 7
                width: parent.width - 24
                spacing: 2

                Text {
                    id: sender
                    visible: !row.outgoing && text !== ""
                    width: Math.min(implicitWidth, bubble.room)
                    text: row.senderName
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.accent
                    font { pixelSize: 12; weight: Font.DemiBold }
                }
                Text {
                    id: bodyText
                    width: bubble.room
                    text: row.body
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: row.supported ? Theme.text : Theme.dim
                    font { pixelSize: 15; italic: !row.supported }
                }
                Text {
                    id: timeText
                    text: row.time
                    textFormat: Text.PlainText
                    color: Theme.dim
                    font.pixelSize: 11
                }
            }
        }
    }
}
