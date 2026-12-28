import QtQuick

// What two people compare to know that nobody is between them.
Question {
    id: dialog

    required property MessageModel messages
    required property string name

    objectName: "safetyDialog"
    title: Words.of("encryption.code")
    message: Words.of("encryption.code.how", { name: name })
    Component.onCompleted: messages.loadSafetyCode()

    Grid {
        anchors.horizontalCenter: parent.horizontalCenter
        columns: 4
        columnSpacing: 22
        rowSpacing: 10

        Repeater {
            model: dialog.messages.safetyCode.match(/.{5}/g) ?? []

            Text {
                required property string modelData
                text: modelData
                color: Theme.text
                font { pixelSize: 20; weight: Font.DemiBold; features: { "tnum": 1 } }
            }
        }
    }
    buttons: [
        ActionButton {
            objectName: "copyCode"
            enabled: dialog.messages.safetyCode !== ""
            text: Words.of("encryption.code.copy")
            onClicked: dialog.messages.copyWords(dialog.messages.safetyCode.match(/.{5}/g).join(" "))
        },
        ActionButton {
            objectName: "closeCode"
            kind: "main"
            text: Words.of("app.close")
            onClicked: dialog.close()
        }
    ]
}
