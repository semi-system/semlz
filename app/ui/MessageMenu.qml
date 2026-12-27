import QtQuick
import QtQuick.Controls.Basic

// What can be done with one message.
Popup {
    id: menu

    // Taken from the message when the menu opens, so that it stays the same while it is open.
    required property var message
    // Whether the server can be asked for something.
    property bool ready
    signal replyChosen()
    signal reactionChosen(string icon)
    signal copyChosen()
    signal recallChosen()
    signal hideChosen()

    readonly property bool settled: ready && message.onServer && !message.recalled
    readonly property var actions: [
        { name: "reply", icon: "reply", text: "Trả lời", shown: settled && message.answerable, run: menu.replyChosen },
        { name: "copy", icon: "copy", text: "Sao chép", shown: message.words, run: menu.copyChosen },
        { name: "recall", icon: "undo", text: "Thu hồi với mọi người", danger: true, shown: settled && message.outgoing && message.answerable, run: menu.recallChosen },
        { name: "hide", icon: "trash", text: "Xóa ở phía tôi", danger: true, shown: (ready || !message.onServer) && !message.sending, run: menu.hideChosen }
    ].filter(action => action.shown)
    // The same codes as in the engine.
    readonly property var icons: [["/-heart", "❤️"], ["/-strong", "👍"], [":>", "😆"], [":o", "😮"], [":-((", "😭"], [":-h", "😡"]]

    objectName: "messageMenu"
    padding: 0
    focus: true
    background: null

    contentItem: Column {
        spacing: 8

        Rectangle {
            visible: menu.settled
            width: reactions.width + 20
            height: 46
            radius: 23
            color: Theme.card
            border { width: 1; color: Theme.line }

            Row {
                id: reactions
                anchors.centerIn: parent

                Repeater {
                    model: menu.settled ? menu.icons : []

                    AbstractButton {
                        id: reaction
                        required property var modelData
                        readonly property bool mine: menu.message.mine.includes(modelData[0])

                        objectName: "react " + modelData[0]
                        width: 38
                        height: 38
                        text: modelData[1]
                        onClicked: {
                            menu.reactionChosen(modelData[0]);
                            menu.close();
                        }
                        background: Rectangle {
                            radius: 19
                            color: reaction.mine ? Theme.selected : reaction.hovered ? Theme.hover : "transparent"
                            border { width: reaction.visualFocus ? 2 : 0; color: Theme.accent }
                        }
                        contentItem: Text {
                            text: reaction.text
                            font.pixelSize: 21
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                        }
                    }
                }
            }
        }
        Rectangle {
            visible: menu.actions.length > 0
            width: 236
            height: list.height + 12
            radius: 12
            color: Theme.card
            border { width: 1; color: Theme.line }

            Column {
                id: list
                y: 6
                x: 6
                width: parent.width - 12

                Repeater {
                    model: menu.actions

                    AbstractButton {
                        id: entry
                        required property var modelData
                        readonly property color ink: modelData.danger ? Theme.error : Theme.text

                        objectName: "menu " + modelData.name
                        width: list.width
                        height: 36
                        text: modelData.text
                        onClicked: {
                            // Closing takes this menu away, so it comes last.
                            modelData.run();
                            menu.close();
                        }
                        background: Rectangle {
                            radius: 8
                            color: entry.hovered || entry.visualFocus ? Theme.hover : "transparent"
                        }
                        Icon {
                            x: 10
                            anchors.verticalCenter: parent.verticalCenter
                            name: entry.modelData.icon
                            size: 18
                            color: entry.modelData.danger ? entry.ink : Theme.dim
                        }
                        contentItem: Text {
                            leftPadding: 40
                            verticalAlignment: Text.AlignVCenter
                            text: entry.text
                            color: entry.ink
                            font.pixelSize: 14
                        }
                    }
                }
            }
        }
    }
}
