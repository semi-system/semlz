import QtQuick
import QtQuick.Controls.Basic

// Makes a new reminder for everyone in the conversation.
Question {
    id: dialog

    required property ReminderModel reminders
    readonly property double time: dialog.reminders.timeOf(day.text, clock.text)
    readonly property bool ready: words.text.trim() !== "" && time > 0 && !reminders.busy
    property int repeat: ReminderModel.Never

    function submit() {
        if (ready)
            reminders.create(words.text, time, repeat);
    }

    objectName: "reminderDialog"
    title: Words.of("reminder.create")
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
                text: dialog.reminders.dayOf(dialog.reminders.soon())
                placeholderText: Words.of("reminder.day")
                inputMethodHints: Qt.ImhDate
                wrong: text !== "" && dialog.time === 0
                onAccepted: dialog.submit()
            }
            TextInputField {
                id: clock
                objectName: "reminderTime"
                width: 110
                text: Qt.formatTime(new Date(dialog.reminders.soon()), "HH:mm")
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
            text: Words.of("reminder.confirm")
            enabled: dialog.ready
            onClicked: dialog.submit()
        }
    ]
}
