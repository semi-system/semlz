import QtQuick
import QtQuick.Controls.Basic

// A question to a group, with what everyone has chosen so far. A click chooses.
Item {
    id: card

    required property Board board
    required property string poll
    // Until the answers are there.
    property string question
    property bool ready: true
    // Among all polls of the group, and not in the conversation.
    property bool onBoard
    property real room: 340
    readonly property var details: board.polls[poll]
    readonly property bool known: details !== undefined
    readonly property bool open: known && !details.closed && ready

    implicitWidth: Math.min(room, 340)
    implicitHeight: lines.height
    width: implicitWidth
    height: implicitHeight
    objectName: "poll " + poll
    Component.onCompleted: board.ask(poll)
    onPollChanged: board.ask(poll)
    // Forgotten when another conversation was open in between.
    onKnownChanged: if (!known) board.ask(poll)

    Column {
        id: lines
        width: parent.width
        spacing: 8

        Text {
            width: parent.width
            text: card.details?.question ?? card.question
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.text
            font { pixelSize: 16; weight: Font.DemiBold }
        }
        Text {
            width: parent.width
            text: !card.known ? Words.of("app.loading")
                  : [card.details.closed ? Words.of("poll.closed") : Words.of(card.details.several ? "poll.several" : "poll.single"),
                     card.details.until && !card.details.closed ? Words.of("poll.until", { time: card.details.until }) : "",
                     card.details.anonymous ? Words.of("poll.anonymous") : ""].filter(part => part).join(" · ")
            wrapMode: Text.Wrap
            color: Theme.dim
            font.pixelSize: 12
        }
        Repeater {
            model: card.details?.options ?? []

            AbstractButton {
                id: option
                required property var modelData
                objectName: "choose " + modelData.text
                width: card.width
                height: Math.max(36, words.implicitHeight + 16)
                enabled: card.open && !card.board.busy
                text: modelData.text
                Accessible.role: card.details.several ? Accessible.CheckBox : Accessible.RadioButton
                Accessible.checked: modelData.ours
                onClicked: card.board.choose(card.poll, modelData.id)
                ToolTip.visible: hovered && modelData.names !== ""
                ToolTip.delay: 400
                ToolTip.text: modelData.names
                background: Rectangle {
                    radius: 8
                    color: option.hovered && option.enabled ? Theme.hover : Theme.field
                    border { width: option.modelData.ours || option.visualFocus ? 1.5 : 0; color: Theme.accent }
                    Rectangle {
                        width: parent.width * option.modelData.share
                        height: parent.height
                        radius: 8
                        color: Theme.accent
                        opacity: 0.22
                        Behavior on width { NumberAnimation { duration: 160 } }
                    }
                }
                contentItem: Item {
                    Rectangle {
                        id: mark
                        x: 10
                        anchors.verticalCenter: parent.verticalCenter
                        width: 18
                        height: 18
                        radius: card.details?.several ? 5 : 9
                        color: option.modelData.ours ? Theme.accent : "transparent"
                        border { width: option.modelData.ours ? 0 : 1.5; color: Theme.dim }
                        Icon {
                            anchors.centerIn: parent
                            visible: option.modelData.ours
                            name: "tick"
                            size: 14
                            color: Theme.accentText
                        }
                    }
                    Text {
                        id: words
                        anchors { left: mark.right; leftMargin: 10; right: votes.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                        text: option.text
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Theme.text
                        font.pixelSize: 14
                    }
                    Text {
                        id: votes
                        anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                        visible: !(card.details?.hidden ?? false)
                        text: option.modelData.votes
                        color: Theme.dim
                        font { pixelSize: 13; weight: Font.DemiBold }
                    }
                }
            }
        }
        TextInputField {
            id: more
            objectName: "pollMore"
            visible: card.open && card.details.extendable
            width: parent.width
            implicitHeight: 36
            maximumLength: 200
            placeholderText: Words.of("poll.add")
            Accessible.name: placeholderText
            onAccepted: {
                if (text.trim() === "")
                    return;
                card.board.addOption(card.poll, text.trim());
                clear();
            }
        }
        Item {
            width: parent.width
            // Two buttons leave no room for words beside them.
            height: share.visible ? 58 : 34
            visible: card.known
            Text {
                y: share.visible ? 2 : (parent.height - height) / 2
                text: card.details?.hidden ? Words.of("poll.hidden") : Words.of("poll.voters", { count: card.details?.voters ?? 0 })
                color: Theme.dim
                font.pixelSize: 13
            }
            ActionButton {
                id: share
                objectName: "sharePoll"
                // Whoever has it before their eyes in the conversation needs it no second time.
                visible: card.open && card.onBoard && !close.asking
                anchors { right: close.visible ? close.left : parent.right; rightMargin: close.visible ? 6 : 0; bottom: parent.bottom }
                implicitHeight: 30
                kind: "link"
                enabled: !card.board.busy
                text: Words.of("poll.share")
                onClicked: card.board.sharePoll(card.poll)
            }
            ActionButton {
                id: close
                objectName: "closePoll"
                // What cannot be taken back takes a second press.
                property bool asking
                visible: card.open && card.details.ours
                anchors { right: parent.right; bottom: parent.bottom; bottomMargin: share.visible ? 0 : 2 }
                implicitHeight: 30
                kind: asking ? "danger" : "link"
                enabled: !card.board.busy
                text: Words.of(asking ? "poll.closeSure" : "poll.close")
                onActiveFocusChanged: if (!activeFocus) asking = false
                onClicked: {
                    if (asking)
                        card.board.closePoll(card.poll);
                    asking = !asking;
                    forceActiveFocus();
                }
            }
        }
    }
}
