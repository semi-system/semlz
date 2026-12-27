import QtQuick

// Stands in front of a hidden conversation until someone enters the digits.
Item {
    id: door

    required property ConversationModel conversations

    Column {
        anchors.centerIn: parent
        width: Math.min(300, parent.width - 40)
        spacing: 14

        Icon {
            anchors.horizontalCenter: parent.horizontalCenter
            name: "lock"
            size: 34
        }
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: Words.of("hidden.enter")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.text
            font.pixelSize: 15
        }
        TextInputField {
            id: digits
            objectName: "hiddenDigits"
            width: parent.width
            horizontalAlignment: TextInput.AlignHCenter
            echoMode: TextInput.Password
            inputMethodHints: Qt.ImhDigitsOnly | Qt.ImhSensitiveData | Qt.ImhNoPredictiveText
            maximumLength: 4
            wrong: refused.visible
            Accessible.name: Words.of("hidden.enter")
            onTextEdited: refused.visible = text.length === 4 && !door.conversations.openHidden(text)
            Component.onCompleted: forceActiveFocus()
        }
        Text {
            id: refused
            objectName: "digitsRefused"
            width: parent.width
            visible: false
            horizontalAlignment: Text.AlignHCenter
            text: Words.of("hidden.wrong")
            textFormat: Text.PlainText
            color: Theme.error
            font.pixelSize: 13
        }
    }
}
