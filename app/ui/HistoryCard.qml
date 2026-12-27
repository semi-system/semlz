import QtQuick
import QtQuick.Controls.Basic

// Asks the phone for older messages, and tells how it goes.
Rectangle {
    id: card

    required property MessageModel messages
    // Whether the server can be reached.
    property bool ready: true
    property int days: 30

    width: parent?.width ?? 0
    height: content.height + 32
    radius: 11
    color: Theme.sidebar
    border { width: 1; color: Theme.line }

    History {
        id: history
        messages: card.messages
    }
    Column {
        id: content
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 }
        spacing: 12

        Text {
            width: parent.width
            text: Words.of("history.title")
            wrapMode: Text.Wrap
            color: Theme.text
            font.pixelSize: 15
        }
        Text {
            objectName: "historyState"
            width: parent.width
            text: history.step === History.Calling ? Words.of("history.calling")
                  : history.step === History.Asking ? Words.of("history.asking")
                  : history.packing ? Words.of("history.packing")
                  : history.step === History.Receiving ? Words.of("history.receiving", { count: history.arrived })
                  : history.result === History.Done ? Words.of(history.arrived > 0 ? "history.done" : "history.nothing", { count: history.arrived })
                  : history.result === History.Declined ? Words.of("history.declined")
                  : history.result === History.NoAnswer ? Words.of("history.noAnswer")
                  : history.result === History.NotNow ? Words.of("history.notNow")
                  : history.result === History.Failed ? Words.of("history.failed")
                  : Words.of("history.detail")
            wrapMode: Text.Wrap
            lineHeight: 1.15
            color: [History.Declined, History.NoAnswer, History.NotNow, History.Failed].includes(history.result) && history.step === History.Idle ? Theme.error : Theme.dim
            font.pixelSize: 13
        }
        Rectangle {
            visible: history.step === History.Receiving
            width: parent.width
            height: 6
            radius: 3
            color: Theme.field
            Rectangle {
                width: parent.width * history.progress
                height: parent.height
                radius: 3
                color: Theme.accent
                Behavior on width { NumberAnimation { duration: 200 } }
            }
        }
        Flow {
            width: parent.width
            spacing: 10
            Segmented {
                visible: history.step === History.Idle
                options: [{ value: 7, text: Words.of("history.week") }, { value: 30, text: Words.of("history.month") }, { value: 365, text: Words.of("history.year") },
                          { value: 0, text: Words.of("history.all") }]
                value: card.days
                onChosen: value => card.days = value
            }
            ActionButton {
                objectName: "bringHistory"
                visible: history.step === History.Idle
                implicitHeight: 36
                kind: "main"
                enabled: card.ready
                text: Words.of("history.bring")
                onClicked: history.bring(card.days)
            }
            ActionButton {
                objectName: "stopHistory"
                visible: history.step !== History.Idle
                implicitHeight: 36
                text: Words.of("history.stop")
                onClicked: history.stop()
            }
        }
    }
}
