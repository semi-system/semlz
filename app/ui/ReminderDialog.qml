import QtQuick
import QtQuick.Controls.Basic

// Makes a reminder for everyone in the conversation, or changes one.
Question {
    id: dialog

    required property ReminderModel reminders
    readonly property double time: dialog.reminders.timeOf(day.text, clock.text)
    readonly property bool ready: words.text.trim() !== "" && time > 0 && !reminders.busy
    // As in ReminderModel.coming, or nothing for a new one.
    property var changes
    readonly property double begin: changes?.start ?? reminders.soon()
    property int repeat: changes?.kind ?? ReminderModel.Never

    function submit() {
        if (!ready)
            return;
        if (changes)
            reminders.change(changes.id, words.text, time, repeat);
        else
            reminders.create(words.text, time, repeat);
    }

    objectName: "reminderDialog"
    title: Words.of(changes ? "reminder.change" : "reminder.create")
    message: Words.of("reminder.forEveryone")
    onOpened: words.forceActiveFocus()

    Connections {
        target: dialog.reminders
        function onDone() { dialog.close(); }
    }

    Column {
        width: parent.width
        spacing: 14

        TextInputField {
            id: words
            objectName: "reminderTitle"
            width: parent.width
            text: dialog.changes?.title ?? ""
            placeholderText: Words.of("reminder.title")
            maximumLength: 200
            onAccepted: dialog.submit()
        }
        Row {
            width: parent.width
            spacing: 10

            TextInputField {
                id: day
                objectName: "reminderDay"
                width: parent.width - clock.width - 10
                text: dialog.reminders.dayOf(dialog.begin)
                placeholderText: Words.of("reminder.day")
                inputMethodHints: Qt.ImhDate
                wrong: text !== "" && dialog.time === 0
                onAccepted: dialog.submit()
            }
            TextInputField {
                id: clock
                objectName: "reminderTime"
                width: 110
                text: Qt.formatTime(new Date(dialog.begin), "HH:mm")
                placeholderText: Words.of("reminder.time")
                inputMethodHints: Qt.ImhTime
                wrong: text !== "" && dialog.time === 0
                onAccepted: dialog.submit()
            }
        }
        Text {
            width: parent.width
            text: dialog.time > 0 ? dialog.reminders.inWords(dialog.time) : Words.of("reminder.wrongTime")
            wrapMode: Text.Wrap
            color: dialog.time > 0 ? Theme.dim : Theme.error
            font.pixelSize: 13
        }
        Segmented {
            options: [{ value: ReminderModel.Never, text: Words.of("reminder.once") }, { value: ReminderModel.Daily, text: Words.of("reminder.daily") },
                      { value: ReminderModel.Weekly, text: Words.of("reminder.weekly") }, { value: ReminderModel.Monthly, text: Words.of("reminder.monthly") }]
            value: dialog.repeat
            onChosen: value => dialog.repeat = value
        }
    }
    buttons: [
        ActionButton {
            text: Words.of("app.cancel")
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "createReminder"
            kind: "main"
            text: Words.of(dialog.changes ? "lock.save" : "reminder.confirm")
            enabled: dialog.ready
            onClicked: dialog.submit()
        }
    ]
}
