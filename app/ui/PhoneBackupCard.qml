import QtQuick
import QtQuick.Controls.Basic

// Hands the messages that are here to the phone, and tells how it goes.
Rectangle {
    id: card

    // Belongs to someone who stays when this card goes away.
    required property HistoryFile keeper
    property bool ready: true
    readonly property bool idle: keeper.act === HistoryFile.Nothing

    width: parent?.width ?? 0
    height: content.height + 32
    radius: 11
    color: Theme.sidebar
    border { width: 1; color: Theme.line }

    Column {
        id: content
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 }
        spacing: 12

        Text {
            width: parent.width
            text: Words.of("phoneBackup.title")
            wrapMode: Text.Wrap
            color: Theme.text
            font.pixelSize: 15
        }
        Text {
            readonly property var failures: ({
                [HistoryFile.NothingToGive]: "phoneBackup.nothing",
                [HistoryFile.Refused]: "phoneBackup.refused",
                [HistoryFile.NotGiven]: "phoneBackup.failed"
            })
            readonly property bool failed: card.idle && failures[card.keeper.result] !== undefined

            objectName: "phoneBackupState"
            width: parent.width
            text: !card.idle ? Words.of("phoneBackup.giving")
                  : failed ? Words.of(failures[card.keeper.result])
                  : card.keeper.result === HistoryFile.Given ? Words.of("phoneBackup.given", { count: card.keeper.count })
                  : Words.of("phoneBackup.detail")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            lineHeight: 1.15
            color: failed ? Theme.error : Theme.dim
            font.pixelSize: 13
        }
        Rectangle {
            visible: !card.idle
            width: parent.width
            height: 6
            radius: 3
            color: Theme.field
            Rectangle {
                width: parent.width * card.keeper.progress
                height: parent.height
                radius: 3
                color: Theme.accent
                Behavior on width { NumberAnimation { duration: 200 } }
            }
        }
        ActionButton {
            objectName: "giveToPhone"
            implicitHeight: 36
            enabled: card.ready || !card.idle
            text: Words.of(card.idle ? "phoneBackup.give" : "history.stop")
            onClicked: card.idle ? card.keeper.giveToPhone() : card.keeper.stop()
        }
    }
}
