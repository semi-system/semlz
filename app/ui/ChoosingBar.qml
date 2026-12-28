import QtQuick

// What can be done with all of the chosen messages at once. Stands where a message is written otherwise.
Rectangle {
    id: bar

    // Entries of `chosen` in MessageList.
    property var chosen: []
    // How many of them can be taken back.
    property int recallable: 0
    signal copyChosen()
    signal forwardChosen()
    signal recallChosen()
    signal hideChosen()
    signal finished()

    function all(what) {
        return chosen.length > 0 && chosen.every(entry => entry[what]);
    }

    objectName: "choosingBar"
    color: Theme.window
    Component.onCompleted: forceActiveFocus()
    Keys.onEscapePressed: finished()

    Rectangle {
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 12; leftMargin: 16; rightMargin: 16 }
        height: 52
        radius: 14
        color: Theme.field

        IconButton {
            id: done
            objectName: "stopChoosing"
            anchors { left: parent.left; leftMargin: 9; verticalCenter: parent.verticalCenter }
            drawing: "close"
            text: Words.of("choosing.stop")
            onClicked: bar.finished()
        }
        Text {
            objectName: "chosenCount"
            anchors { left: done.right; leftMargin: 8; right: acts.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
            text: bar.chosen.length > 0 ? Words.of("choosing.count", { count: bar.chosen.length }) : Words.of("choosing.none")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 14; weight: Font.DemiBold }
        }
        Row {
            id: acts
            anchors { right: parent.right; rightMargin: 9; verticalCenter: parent.verticalCenter }
            spacing: 6

            IconButton {
                objectName: "copyAll"
                drawing: "copy"
                text: Words.of("message.copy")
                enabled: bar.chosen.some(entry => entry.words)
                onClicked: bar.copyChosen()
            }
            IconButton {
                objectName: "forwardAll"
                drawing: "forward"
                text: Words.of("message.forward")
                enabled: bar.all("forwardable")
                onClicked: bar.forwardChosen()
            }
            SureButton {
                objectName: "recallAll"
                drawing: "undo"
                text: Words.of("message.recall")
                sureText: Words.of("choosing.recall", { count: bar.recallable })
                enabled: bar.recallable > 0
                onConfirmed: bar.recallChosen()
            }
            IconButton {
                objectName: "hideAll"
                drawing: "trash"
                text: Words.of("message.hide")
                enabled: bar.all("hideable")
                onClicked: bar.hideChosen()
            }
        }
    }
}
