import QtQuick

// Chooses the four digits that show hidden conversations.
Question {
    id: dialog

    required property ConversationModel conversations
    // To be hidden once there are digits, or empty.
    property string key
    property bool changing
    property bool waiting
    property string problem
    readonly property bool ready: !waiting && (!changing || old.acceptableInput) && fresh.acceptableInput && fresh.text === again.text

    function submit() {
        if (!ready)
            return;
        problem = "";
        waiting = true;
        conversations.setHiddenPin(old.text, fresh.text);
    }

    objectName: "hiddenPinDialog"
    title: Words.of(changing ? "hidden.change" : "hidden.choose")
    message: Words.of("hidden.explained")
    Component.onCompleted: changing = conversations.hasHiddenPin()
    onOpened: (changing ? old : fresh).forceActiveFocus()

    Connections {
        target: dialog.conversations
        function onPinSaved() {
            if (dialog.key !== "")
                dialog.conversations.setHidden(dialog.key, true);
            dialog.close();
        }
        function onPinRefused(wrong) {
            dialog.waiting = false;
            dialog.problem = Words.of(wrong ? "hidden.wrong" : "chats.changeFailed");
        }
    }

    component Digits: TextInputField {
        width: parent?.width ?? 0
        echoMode: TextInput.Password
        inputMethodHints: Qt.ImhDigitsOnly | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
        maximumLength: 4
        validator: RegularExpressionValidator { regularExpression: /[0-9]{4}/ }
        Accessible.name: placeholderText
        onAccepted: dialog.submit()
    }

    Column {
        width: parent.width
        spacing: 10

        Digits {
            id: old
            objectName: "oldDigits"
            visible: dialog.changing
            placeholderText: Words.of("hidden.old")
        }
        Digits {
            id: fresh
            objectName: "newDigits"
            placeholderText: Words.of("hidden.new")
        }
        Digits {
            id: again
            objectName: "sameDigits"
            wrong: text !== "" && !fresh.text.startsWith(text)
            placeholderText: Words.of("hidden.again")
        }
        Text {
            objectName: "digitsProblem"
            width: parent.width
            visible: text !== ""
            text: dialog.problem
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
            objectName: "saveDigits"
            kind: "main"
            text: Words.of("lock.save")
            enabled: dialog.ready
            onClicked: dialog.submit()
        }
    ]
}
