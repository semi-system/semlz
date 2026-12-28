import QtQuick
import QtQuick.Controls.Basic

// Stickers that could be sent instead of what is being written.
Rectangle {
    id: strip

    required property StickerHints hints
    signal chosen(int place)

    objectName: "stickerHints"
    readonly property int room: hints.stickers.length * 76 - 4
    // As wide as it may get.
    required property real most
    width: Math.min(room + close.width + 18, most)
    height: 84
    radius: 12
    color: Theme.card
    border { width: 1; color: Theme.line }

    ListView {
        id: row
        anchors { left: parent.left; right: close.left; top: parent.top; bottom: parent.bottom; margins: 6 }
        orientation: ListView.Horizontal
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        spacing: 4
        model: strip.hints.stickers

        delegate: AbstractButton {
            id: cell
            required property var modelData
            required property int index
            objectName: "hint " + index
            width: 72
            height: 72
            focusPolicy: Qt.TabFocus
            text: Words.of("stickers.send")
            onClicked: strip.chosen(index)
            background: Rectangle {
                radius: 10
                color: cell.hovered || cell.visualFocus ? Theme.hover : "transparent"
            }
            contentItem: Item {
                Image {
                    readonly property int side: Math.round(width * Screen.devicePixelRatio)
                    anchors { fill: parent; margins: 4 }
                    source: cell.modelData.source
                    sourceSize: Qt.size(side, side)
                    fillMode: Image.PreserveAspectFit
                }
            }
        }
    }
    IconButton {
        id: close
        objectName: "dismissHints"
        anchors { right: parent.right; top: parent.top; margins: 4 }
        width: 28
        height: 28
        drawing: "close"
        drawingSize: 14
        text: Words.of("app.close")
        onClicked: strip.hints.dismiss()
    }
}
