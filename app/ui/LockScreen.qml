import QtQuick

// Stands in place of everything else until the code is there.
Rectangle {
    id: screen

    required property AppLock appLock
    property string problem

    color: Theme.window
    focus: true

    function submit() {
        if (code.text === "" || appLock.busy || appLock.wait > 0)
            return;
        problem = "";
        appLock.unlock(code.text);
        code.clear();
    }

    Connections {
        target: screen.appLock
        function onRefused(refusal) {
            screen.problem = Words.of(refusal === AppLock.WrongCode ? "lock.wrong"
                                      : refusal === AppLock.NotDeleted ? "account.failed.delete" : "lock.noKeyStore");
            code.forceActiveFocus();
        }
    }
    Column {
        anchors.centerIn: parent
        width: 320
        spacing: 14

        Icon {
            anchors.horizontalCenter: parent.horizontalCenter
            name: "lock"
            size: 44
            color: Theme.accent
        }
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: Words.of("lock.title")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.text
            font { pixelSize: 20; weight: Font.DemiBold }
        }
        TextInputField {
            id: code
            objectName: "passcode"
            width: parent.width
            focus: true
            horizontalAlignment: Text.AlignHCenter
            echoMode: TextInput.Password
            inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
            placeholderText: Words.of("lock.code")
            Accessible.name: placeholderText
            wrong: screen.problem !== ""
            enabled: screen.appLock.wait === 0
            onAccepted: screen.submit()
            onEnabledChanged: if (enabled) forceActiveFocus()
            Component.onCompleted: forceActiveFocus()
        }
        Text {
            objectName: "lockProblem"
            width: parent.width
            visible: text !== ""
            horizontalAlignment: Text.AlignHCenter
            text: screen.appLock.wait > 0 ? Words.of("lock.wait", { seconds: screen.appLock.wait }) : screen.problem
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.error
            font.pixelSize: 13
        }
        ActionButton {
            objectName: "unlock"
            width: parent.width
            implicitHeight: 46
            kind: "main"
            text: Words.of("lock.open")
            enabled: code.text !== "" && !screen.appLock.busy && screen.appLock.wait === 0
            onClicked: screen.submit()
        }
        ActionButton {
            objectName: "forgotPasscode"
            anchors.horizontalCenter: parent.horizontalCenter
            kind: "link"
            text: Words.of("lock.forgot")
            onClicked: forgotten.active = true
        }
    }
    Loader {
        id: forgotten
        active: false
        sourceComponent: Question {
            id: question
            title: Words.of("lock.forgot")
            message: Words.of("lock.forgotMessage")
            visible: true
            onClosed: forgotten.active = false
            buttons: [
                ActionButton {
                    text: Words.of("app.cancel")
                    onClicked: question.close()
                },
                ActionButton {
                    objectName: "deleteEverything"
                    kind: "danger"
                    text: Words.of("lock.deleteEverything")
                    onClicked: {
                        screen.appLock.forget();
                        question.close();
                    }
                }
            ]
        }
    }
}
