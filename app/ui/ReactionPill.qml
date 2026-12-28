import QtQuick

// The icons under a message, and how many people chose them.
Rectangle {
    id: pill

    property var reactions: []
    readonly property int total: reactions.reduce((sum, reaction) => sum + reaction.count, 0)
    signal chosen()

    objectName: "reactions"
    width: row.implicitWidth + 14
    height: 24
    radius: 12
    color: Theme.card
    border { width: 1; color: reactions.some(reaction => reaction.mine) ? Theme.accent : Theme.line }

    Row {
        id: row
        anchors.centerIn: parent
        spacing: 3

        Repeater {
            model: pill.reactions.slice(0, 3)

            FaceMark {
                required property var modelData
                anchors.verticalCenter: parent.verticalCenter
                face: modelData.picture
                signs: modelData.icon
                size: source ? 16 : 13
            }
        }
        Text {
            visible: pill.total > 1
            text: pill.total
            color: Theme.dim
            font.pixelSize: 12
        }
    }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: pill.chosen() }
}
