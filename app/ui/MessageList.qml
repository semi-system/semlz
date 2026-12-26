import QtQuick
import QtQuick.Controls.Basic

// Row 0 is the newest message and sits at the bottom.
ListView {
    id: list
    objectName: "messageList"

    // The same order as in MessageRow.
    enum State { Sending, Sent, Failed, Uncertain }
    // Whether trying again can work at the moment.
    property bool canSend: true
    signal retryChosen(var localId)
    signal checkChosen(var localId)
    signal revealChosen(var localId, bool shown)

    readonly property real toOldest: contentY - originY
    readonly property real toNewest: originY + contentHeight - contentY - height
    property bool stay: true // at the newest message, during an update
    property bool jumping: false
    // A row in the middle of the screen during an update, and where it was.
    property var anchorId
    property real anchorY

    verticalLayoutDirection: ListView.BottomToTop
    clip: true
    reuseItems: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}

    // Keeps at least a screenful loaded beyond both edges.
    function loadAtEdges() {
        if (toOldest < height)
            model?.loadOlder();
        if (toNewest < height)
            model?.loadNewer();
    }
    function returnToAnchor() {
        const item = itemAtIndex(model.rowOf(anchorId));
        const moved = item ? item.y - contentY - anchorY : 0;
        if (Math.abs(moved) > 0.5)
            contentY += moved;
    }
    function jumpToNewest() {

        jumping = model.showNewest();
        if (!jumping)
            positionViewAtBeginning();
    }
    onToOldestChanged: loadAtEdges()
    onToNewestChanged: loadAtEdges()
    Connections {
        target: list.model
        // An edge reached during a load was ignored, so look again.
        function onLoadingChanged() {
            Qt.callLater(list.loadAtEdges);
            if (!list.model.loading)
                list.jumping = false;
        }
        // Row heights are estimates until the rows are created, so the view alone may stop short
        // of the newest message. And rows below the reader may change their height.
        function onAboutToUpdate() {
            list.stay = list.jumping || list.toNewest < 1;
            const middle = list.contentY + list.height / 2;
            const item = list.stay ? null : list.itemAt(1, middle) ?? list.itemAt(1, middle + 60);
            list.anchorId = item?.localId;
            list.anchorY = item ? item.y - list.contentY : 0;
        }
        function onUpdated() {
            list.jumping = false;
            // At once: done later, it would undo a move the person makes in between.
            list.forceLayout();
            if (list.stay)
                list.positionViewAtBeginning();
            else if (list.anchorId !== undefined)
                list.returnToAnchor();
        }
    }

    delegate: Item {
        id: row

        required property var localId
        required property string body
        required property string senderName
        required property string time
        required property string day
        required property bool outgoing
        required property bool supported
        required property bool firstInGroup
        required property bool lastInGroup
        required property int messageState
        required property bool recalled
        required property bool revealed
        required property bool revealable
        readonly property bool hidden: recalled && !revealed
        readonly property bool settled: messageState === MessageList.Sent
        readonly property bool troubled: messageState === MessageList.Failed || messageState === MessageList.Uncertain
        readonly property real start: day ? 40 : 0

        width: ListView.view.width
        height: foot.visible ? foot.y + foot.height : bubble.y + bubble.height

        Rectangle {
            visible: row.day !== ""
            anchors.horizontalCenter: parent.horizontalCenter
            y: 10
            width: dayText.implicitWidth + 22
            height: 24
            radius: 12
            color: Theme.field

            Text {
                id: dayText
                anchors.centerIn: parent
                text: row.day
                textFormat: Text.PlainText
                color: Theme.dim
                font.pixelSize: 12
            }
        }
        Text {
            id: sender
            visible: !row.outgoing && row.firstInGroup && row.senderName !== ""
            x: 66
            y: row.start + 10
            width: Math.min(implicitWidth, bubble.room)
            text: row.senderName
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
        Avatar {
            visible: !row.outgoing && row.lastInGroup
            x: 20
            y: bubble.y + bubble.height - height
            width: 32
            height: 32
            name: row.senderName || Theme.unnamed
        }
        Rectangle {
            id: bubble

            readonly property real room: Math.min(row.width * 0.72, 560) - 28

            x: row.outgoing ? row.width - width - 20 : 62
            y: sender.visible ? sender.y + sender.height + 4 : row.start + (row.firstInGroup ? 10 : 3)
            width: Math.min(bodyText.implicitWidth, room) + 28
            height: bodyText.height + 18
            radius: 16
            color: row.hidden ? "transparent" : row.outgoing ? Theme.outgoing : Theme.incoming
            border { width: row.recalled ? 1 : 0; color: Theme.line }
            opacity: row.messageState === MessageList.Sending ? 0.65 : 1

            Text {
                id: bodyText
                x: 14
                y: 9
                width: bubble.room
                text: row.body
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: row.supported && !row.hidden ? Theme.text : Theme.dim
                font { pixelSize: 15; italic: !row.supported || row.hidden }
            }
        }
        Item {
            id: foot
            visible: row.lastInGroup || !row.settled || row.recalled
            y: bubble.y + bubble.height + 4
            width: row.width
            height: 18

            Text {
                id: footText
                visible: !row.troubled
                x: row.outgoing ? foot.width - width - 24 : 66
                text: row.revealed ? row.time + "  Đã thu hồi" : row.recalled ? row.time
                      : row.messageState === MessageList.Sending ? "Đang gửi…" : row.outgoing ? row.time + "  ✓ Đã gửi" : row.time
                textFormat: Text.PlainText
                color: Theme.dim
                font.pixelSize: 12
            }
            Loader {
                active: row.revealable
                x: row.outgoing ? footText.x - width - 10 : footText.x + footText.width + 10

                sourceComponent: Text {
                    objectName: "reveal"
                    text: row.revealed ? "Ẩn" : "Xem lại"
                    textFormat: Text.PlainText
                    color: Theme.accent
                    font { pixelSize: 12; weight: Font.DemiBold }

                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    TapHandler {
                        margin: 6
                        onTapped: list.revealChosen(row.localId, !row.revealed)
                    }
                }
            }
            // Rare, so it is only created when needed.
            Loader {
                active: row.troubled
                anchors { right: parent.right; rightMargin: 20 }

                sourceComponent: Row {
                    readonly property bool failed: row.messageState === MessageList.Failed

                    spacing: 6

                    Icon {
                        anchors.verticalCenter: parent.verticalCenter
                        name: "warning"
                        size: 16
                        color: reason.color
                    }
                    Text {
                        id: reason
                        text: parent.failed ? "Chưa gửi được" : "Chưa rõ đã gửi hay chưa"
                        textFormat: Text.PlainText
                        color: parent.failed ? Theme.error : Theme.warning
                        font.pixelSize: 12
                    }
                    Text {
                        objectName: "repair"
                        visible: list.canSend
                        text: parent.failed ? "Gửi lại" : "Kiểm tra"
                        textFormat: Text.PlainText
                        color: Theme.accent
                        font { pixelSize: 12; weight: Font.DemiBold }

                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        TapHandler {
                            margin: 6
                            onTapped: row.messageState === MessageList.Failed ? list.retryChosen(row.localId) : list.checkChosen(row.localId)
                        }
                    }
                }
            }
        }
    }

    AbstractButton {
        objectName: "toNewest"
        parent: list
        visible: list.toNewest > list.height
        z: 2
        anchors { right: parent.right; rightMargin: 24; bottom: parent.bottom; bottomMargin: 16 }
        width: 42
        height: 42
        text: "Xuống tin mới nhất"
        onClicked: list.jumpToNewest()
        background: Rectangle {
            radius: 21
            color: Theme.card
            border { width: 1; color: parent.visualFocus ? Theme.accent : Theme.line }
        }
        Icon {
            anchors.centerIn: parent
            name: "down"
        }
    }
}
