import QtQuick
import QtQuick.Controls.Basic

// The next reminder below the name of the conversation. A click shows all of them.
Rectangle {
    id: strip

    required property ReminderModel reminders
    readonly property var next: reminders.coming[0]
    readonly property int others: reminders.coming.length - 1
    readonly property bool inGroup: reminders.messages.conversationKey.startsWith("g:")
    signal changeChosen(var reminder)

    height: next ? 48 : 0
    visible: next !== undefined
    color: hover.hovered ? Theme.hover : Theme.card

    Accessible.role: Accessible.Button
    Accessible.name: Words.of("reminder.named", { title: next?.title ?? "" })
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        onPressedChanged: if (pressed) turn.press()
        onTapped: if (turn.opens()) all.active = true
    }
    Turn { id: turn; open: all.active }

    Icon {
        id: clock
        x: 20
        anchors.verticalCenter: parent.verticalCenter
        name: "clock"
        color: Theme.accent
    }
    Column {
        anchors { left: clock.right; leftMargin: 14; right: more.left; rightMargin: 12; verticalCenter: parent.verticalCenter }

        Text {
            objectName: "nextReminder"
            width: parent.width
            text: strip.next?.title ?? ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 14; weight: Font.DemiBold }
        }
        Text {
            width: parent.width
            text: strip.next?.moment.when ?? ""
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 12
        }
    }
    Text {
        id: more
        anchors { right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
        text: strip.others > 0 ? Words.of("reminder.more", { count: strip.others }) : ""
        color: Theme.accent
        font.pixelSize: 13
    }
    Rectangle {
        anchors.bottom: parent.bottom
        width: parent.width
        height: 1
        color: Theme.line
    }

    Loader {
        id: all
        active: false
        sourceComponent: Popup {
            x: 12
            y: strip.height + 6
            width: strip.width - 24
            height: Math.min(contentHeight + 12, 320)
            padding: 6
            visible: true
            focus: true
            onClosed: all.active = false
            background: Rectangle {
                radius: 12
                color: Theme.card
                border { width: 1; color: Theme.line }
            }
            contentItem: ListView {
                implicitHeight: contentHeight
                clip: true
                model: strip.reminders.coming
                boundsBehavior: Flickable.StopAtBounds

                delegate: Item {
                    id: entry
                    required property var modelData
                    width: ListView.view.width
                    height: (strip.inGroup ? 106 : 66) + (who.visible ? who.height + 6 : 0)
                    readonly property var said: strip.reminders.answers[modelData.id]
                    // Made anew with every change of the list, and so asked for again.
                    Component.onCompleted: if (strip.inGroup && (modelData.yes || modelData.no)) strip.reminders.askAnswers(modelData.id)

                    ReminderCard {
                        x: 8
                        y: 7
                        width: parent.width - 100
                        room: width
                        title: entry.modelData.title
                        moment: ({ month: entry.modelData.moment.month, day: entry.modelData.moment.day,
                                   when: entry.modelData.moment.when + (entry.modelData.repeat ? " · " + entry.modelData.repeat : "") })
                    }
                    Row {
                        x: 80
                        y: 66
                        spacing: 8
                        visible: strip.inGroup

                        component Answer: ActionButton {
                            property bool ours
                            implicitHeight: 32
                            enabled: !strip.reminders.busy && !ours
                            opacity: 1
                            kind: ours ? "main" : ""
                        }
                        Answer {
                            objectName: "reminderYes"
                            ours: entry.modelData.answer === 1
                            text: Words.of("reminder.yes") + (entry.modelData.yes ? " · " + entry.modelData.yes : "")
                            onClicked: strip.reminders.answer(entry.modelData.id, true)
                        }
                        Answer {
                            objectName: "reminderNo"
                            ours: entry.modelData.answer === 2
                            text: Words.of("reminder.no") + (entry.modelData.no ? " · " + entry.modelData.no : "")
                            onClicked: strip.reminders.answer(entry.modelData.id, false)
                        }
                    }
                    Text {
                        id: who
                        objectName: "reminderWho"
                        anchors { left: parent.left; leftMargin: 80; right: parent.right; rightMargin: 12 }
                        y: 104
                        visible: strip.inGroup && text !== ""
                        text: [entry.said?.yes ? Words.of("reminder.whoYes", { names: entry.said.yes }) : "",
                               entry.said?.no ? Words.of("reminder.whoNo", { names: entry.said.no }) : ""].filter(line => line).join("\n")
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        maximumLineCount: 6
                        elide: Text.ElideRight
                        color: Theme.dim
                        font.pixelSize: 12
                    }
                    IconButton {
                        objectName: "changeReminder"
                        anchors { right: remove.left; rightMargin: 2; verticalCenter: remove.verticalCenter }
                        enabled: !strip.reminders.busy
                        drawing: "pencil"
                        text: Words.of("reminder.change")
                        onClicked: {
                            const reminder = entry.modelData;
                            all.active = false;
                            strip.changeChosen(reminder);
                        }
                    }
                    SureButton {
                        id: remove
                        objectName: "removeReminder"
                        anchors { right: parent.right; rightMargin: 6 }
                        y: 16
                        enabled: !strip.reminders.busy
                        text: Words.of("reminder.remove")
                        onConfirmed: strip.reminders.remove(entry.modelData.id)
                    }
                }
            }
        }
    }
    // Nothing left to list.
    onNextChanged: if (!next) all.active = false
}
