import QtQuick
import QtQuick.Controls.Basic

// Asks when a text is to be sent.
Question {
    id: dialog

    // Knows how people write a time.
    required property ReminderModel reminders
    readonly property double time: dialog.reminders.timeOf(day.text, clock.text)
    signal chosen(double time)

    function submit() {
        if (time > 0) {
            chosen(time);
            close();
        }
    }

    objectName: "laterDialog"
    title: Words.of("later.title")
    message: Words.of("later.detail")
    onOpened: clock.forceActiveFocus()

    Column {
        width: parent.width
        spacing: 14

        Row {
            width: parent.width
            spacing: 10

            TextInputField {
                id: day
                objectName: "laterDay"
                width: parent.width - clock.width - 10
                text: dialog.reminders.dayOf(dialog.reminders.soon())
                placeholderText: Words.of("reminder.day")
                inputMethodHints: Qt.ImhDate
                wrong: text !== "" && dialog.time === 0
                onAccepted: dialog.submit()
            }
            TextInputField {
                id: clock
                objectName: "laterTime"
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
    }
    buttons: [
        ActionButton {
            text: Words.of("app.cancel")
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "confirmLater"
            kind: "main"
            text: Words.of("later.confirm")
            enabled: dialog.time > 0
            onClicked: dialog.submit()
        }
    ]
}
