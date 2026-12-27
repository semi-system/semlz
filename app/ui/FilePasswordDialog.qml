import QtQuick

// Asks for the password of a file with the history.
Question {
    id: dialog

    // For a file that is about to be written, so it is typed twice.
    required property bool fresh
    required property var isLongEnough
    readonly property bool ready: fresh ? isLongEnough(password.text) && password.text === again.text : password.text !== ""
    signal decided(string password)

    function submit() {
        if (!ready)
            return;
        // Closing takes the whole dialog away.
        decided(password.text);
        close();
    }

    objectName: "filePasswordDialog"
    title: Words.of(fresh ? "historyFile.choosePassword" : "historyFile.askPassword")
    message: fresh ? Words.of("historyFile.passwordExplained") : ""
    onOpened: password.forceActiveFocus()

    component Secret: TextInputField {
        width: parent?.width ?? 0
        echoMode: TextInput.Password
        inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
        Accessible.name: placeholderText
        onAccepted: dialog.submit()
    }

    Column {
        width: parent.width
        spacing: 10

        Secret {
            id: password
            objectName: "filePassword"
            placeholderText: Words.of(dialog.fresh ? "historyFile.newPassword" : "historyFile.password")
        }
        Secret {
            id: again
            objectName: "samePassword"
            visible: dialog.fresh
            wrong: text !== "" && !password.text.startsWith(text)
            placeholderText: Words.of("historyFile.samePassword")
        }
    }
    buttons: [
        ActionButton {
            text: Words.of("app.cancel")
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "useFilePassword"
            kind: "main"
            text: Words.of(dialog.fresh ? "historyFile.next" : "historyFile.add")
            enabled: dialog.ready
            onClicked: dialog.submit()
        }
    ]
}
