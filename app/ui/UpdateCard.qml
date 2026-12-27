import QtQuick
import QtQuick.Controls.Basic

// Below the list, as long as there is a newer version that nobody has put off.
Rectangle {
    id: card

    readonly property bool failed: Updater.state === Updater.Failed && Updater.version !== ""

    objectName: "updateCard"
    visible: [Updater.Available, Updater.Fetching, Updater.Ready].includes(Updater.state) || failed
    height: visible ? content.height + 24 : 0
    color: Theme.selected

    Column {
        id: content
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
        spacing: 8

        Text {
            width: parent.width - 34
            text: card.failed ? Words.of("update.failed")
                  : Updater.state === Updater.Fetching ? Words.of("update.fetching", { percent: Math.round(Updater.progress * 100) })
                  : Updater.state === Updater.Ready ? Words.of("update.installing")
                  : Words.of("update.available", { app: Application.displayName, version: Updater.version })
            wrapMode: Text.Wrap
            color: Theme.text
            font.pixelSize: 14
        }
        ActionButton {
            objectName: "getUpdate"
            visible: Updater.state === Updater.Available || card.failed
            implicitHeight: 34
            kind: "main"
            text: Words.of(card.failed ? "app.retry" : Updater.installs ? "update.install" : "update.open")
            onClicked: Updater.get()
        }
    }
    IconButton {
        objectName: "laterUpdate"
        visible: Updater.state === Updater.Available || card.failed
        anchors { right: parent.right; top: parent.top; margins: 6 }
        drawing: "close"
        drawingSize: 16
        text: Words.of("update.later")
        onClicked: Updater.dismiss()
    }
}
