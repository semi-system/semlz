import QtQuick

// Sets, changes or takes away the code that opens the application.
Question {
    id: dialog

    required property AppLock appLock
    // Only to take it away.
    property bool removing
    readonly property bool ready: !appLock.busy && appLock.wait === 0 && (!appLock.enabled || old.text !== "")
                                  && (removing || (appLock.isLongEnough(fresh.text) && fresh.text === again.text))
    property string problem

    function submit() {
        if (!ready)
            return;
        problem = "";
        appLock.change(old.text, removing ? "" : fresh.text);
    }

    objectName: "passcodeDialog"
    title: Words.of(removing ? "lock.remove" : appLock.enabled ? "lock.change" : "lock.set")
    message: removing ? "" : Words.of("lock.explained")
    onOpened: (appLock.enabled ? old : fresh).forceActiveFocus()

    Connections {
        target: dialog.appLock
        function onCodeChanged() { dialog.close(); }
        function onRefused(refusal) {
            dialog.problem = Words.of(refusal === AppLock.WrongCode ? "lock.wrong" : "lock.noKeyStore");
            old.clear();
            old.forceActiveFocus();
        }
    }

    component Code: TextInputField {
        width: parent?.width ?? 0
        echoMode: TextInput.Password
        inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
        Accessible.name: placeholderText
        onAccepted: dialog.submit()
    }

    Column {
        width: parent.width
        spacing: 10

        Code {
            id: old
            objectName: "oldPasscode"
            visible: dialog.appLock.enabled
            placeholderText: Words.of("lock.current")
        }
        Code {
            id: fresh
            objectName: "newPasscode"
            visible: !dialog.removing
            placeholderText: Words.of("lock.new")
        }
        Code {
            id: again
            objectName: "samePasscode"
            visible: !dialog.removing
            wrong: text !== "" && !fresh.text.startsWith(text)
            placeholderText: Words.of("lock.again")
        }
        Text {
            objectName: "passcodeProblem"
            width: parent.width
            visible: text !== ""
            text: dialog.appLock.wait > 0 ? Words.of("lock.wait", { seconds: dialog.appLock.wait }) : dialog.problem
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.error
            font.pixelSize: 13
        }
    }
    buttons: [
        ActionButton {
            text: Words.of("app.cancel")
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "savePasscode"
            kind: dialog.removing ? "danger" : "main"
            text: Words.of(dialog.removing ? "lock.remove" : "lock.save")
            enabled: dialog.ready
            onClicked: dialog.submit()
        }
    ]
}
