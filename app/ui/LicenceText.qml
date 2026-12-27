import QtQuick
import QtQuick.Controls.Basic

// A licence as it was written, which is never translated.
Question {
    id: dialog

    property alias text: words.text

    objectName: "licenceDialog"
    width: Math.min(640, parent ? parent.width - 40 : 640)

    ScrollView {
        width: parent.width
        height: Math.min(460, (dialog.parent?.height ?? 600) - 200)
        clip: true

        TextArea {
            id: words
            objectName: "licenceText"
            width: parent.width
            readOnly: true
            textFormat: TextEdit.PlainText
            wrapMode: TextEdit.Wrap
            color: Theme.text
            background: null
            font.pixelSize: 13
        }
    }
    buttons: ActionButton {
        objectName: "closeLicence"
        text: Words.of("app.close")
        onClicked: dialog.close()
    }
}
