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
    title: "Tạo nhắc hẹn"
    message: "Mọi người trong cuộc trò chuyện đều được nhắc."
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
            placeholderText: "Nội dung"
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
                placeholderText: "Ngày/tháng/năm"
                inputMethodHints: Qt.ImhDate
                wrong: text !== "" && dialog.time === 0
                onAccepted: dialog.submit()
            }
            TextInputField {
                id: clock
                objectName: "reminderTime"
                width: 110
                text: Qt.formatTime(new Date(dialog.reminders.soon()), "HH:mm")
                placeholderText: "Giờ:phút"
                inputMethodHints: Qt.ImhTime
                wrong: text !== "" && dialog.time === 0
                onAccepted: dialog.submit()
            }
        }
        Text {
            width: parent.width
            text: dialog.time > 0 ? dialog.reminders.inWords(dialog.time) : "Ngày giờ chưa đúng hoặc đã qua, ví dụ 28/12/2026 và 9:00"
            wrapMode: Text.Wrap
            color: dialog.time > 0 ? Theme.dim : Theme.error
            font.pixelSize: 13
        }
        Segmented {
            options: [{ value: ReminderModel.Never, text: "Một lần" }, { value: ReminderModel.Daily, text: "Hằng ngày" },
                      { value: ReminderModel.Weekly, text: "Hằng tuần" }, { value: ReminderModel.Monthly, text: "Hằng tháng" }]
            value: dialog.repeat
            onChosen: value => dialog.repeat = value
        }
    }
    buttons: [
        ActionButton {
            text: "Hủy"
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "createReminder"
            kind: "main"
            text: "Tạo"
            enabled: dialog.ready
            onClicked: dialog.submit()
        }
    ]
}
