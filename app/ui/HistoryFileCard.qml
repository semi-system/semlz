import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs

// Saves the history to a file, takes one in, and tells how it goes.
Rectangle {
    id: card

    // Belongs to someone who stays when this card goes away.
    required property HistoryFile keeper
    property bool ready: true
    readonly property bool idle: card.keeper.act === HistoryFile.Nothing

    // The password for a new file is chosen first, and one is asked for once there is a file.
    function chosen(url) {
        if (chooser.password !== "") {
            keeper.write(url, chooser.password);
        } else {
            question.file = url;
            question.active = true;
        }
        chooser.password = "";
        chooser.active = false;
    }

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
            text: Words.of("historyFile.title")
            wrapMode: Text.Wrap
            color: Theme.text
            font.pixelSize: 15
        }
        Text {
            readonly property var failures: ({
                [HistoryFile.WrongPassword]: "historyFile.wrongPassword",
                [HistoryFile.OtherAccount]: "historyFile.otherAccount",
                [HistoryFile.Unreadable]: "historyFile.unreadable",
                [HistoryFile.NotWritten]: "historyFile.notWritten",
                [HistoryFile.NotTakenIn]: "historyFile.notTakenIn"
            })
            readonly property bool failed: card.idle && failures[card.keeper.result] !== undefined

            objectName: "historyFileState"
            width: parent.width
            text: card.keeper.act === HistoryFile.Writing ? Words.of("historyFile.writing")
                  : card.keeper.act === HistoryFile.TakingIn ? Words.of("historyFile.takingIn")
                  : failed ? Words.of(failures[card.keeper.result])
                  : card.keeper.result === HistoryFile.Written ? Words.of("historyFile.written", { count: card.keeper.count })
                  : card.keeper.result === HistoryFile.TakenIn ? Words.of("historyFile.takenIn", { count: card.keeper.count })
                  : Words.of("historyFile.detail")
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
        Flow {
            width: parent.width
            spacing: 10
            ActionButton {
                objectName: "writeHistoryFile"
                visible: card.idle
                implicitHeight: 36
                enabled: card.ready
                text: Words.of("historyFile.write")
                onClicked: {
                    question.file = "";
                    question.active = true;
                }
            }
            ActionButton {
                objectName: "takeInHistoryFile"
                visible: card.idle
                implicitHeight: 36
                enabled: card.ready
                text: Words.of("historyFile.takeIn")
                onClicked: {
                    chooser.password = "";
                    chooser.active = true;
                }
            }
            ActionButton {
                objectName: "stopHistoryFile"
                visible: !card.idle
                implicitHeight: 36
                text: Words.of("history.stop")
                onClicked: card.keeper.stop()
            }
        }
    }
    Loader {
        id: question
        property url file
        visible: false
        active: false
        sourceComponent: FilePasswordDialog {
            fresh: question.file.toString() === ""
            isLongEnough: password => card.keeper.isLongEnough(password)
            visible: true
            onClosed: question.active = false
            onDecided: password => {
                if (fresh) {
                    chooser.password = password;
                    chooser.active = true;
                } else {
                    card.keeper.takeIn(question.file, password);
                }
            }
        }
    }
    Loader {
        id: chooser
        // For the file that is written, or empty if one is taken in.
        property string password
        active: false
        sourceComponent: FileDialog {
            readonly property bool saves: chooser.password !== ""
            title: Words.of(saves ? "historyFile.write" : "historyFile.takeIn")
            fileMode: saves ? FileDialog.SaveFile : FileDialog.OpenFile
            defaultSuffix: "semlz"
            nameFilters: ["Semlz (*.semlz)"]
            onAccepted: {
                card.chosen(selectedFile);
            }
            onRejected: {
                chooser.password = "";
                chooser.active = false;
            }
        }
        onLoaded: {
            if (item.saves)
                item.selectedFile = card.keeper.suggestedPlace();
            item.open();
        }
    }
}
