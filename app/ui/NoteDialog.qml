import QtQuick
import QtQuick.Controls.Basic

// Writes on the board of the group.
Question {
    id: dialog

    required property Board board
    // The note to change, or empty for a new one.
    property string note
    property string text

    objectName: "noteDialog"
    title: Words.of(note ? "note.edit" : "note.create")
    onOpened: words.forceActiveFocus()

    Connections {
        target: dialog.board
        function onDone() { dialog.close(); }
    }

    ScrollView {
        width: parent.width
        height: 150
        TextArea {
            id: words
            objectName: "noteText"
            text: dialog.text
            placeholderText: Words.of("note.hint")
            Accessible.name: placeholderText
            placeholderTextColor: Theme.dim
            wrapMode: TextEdit.Wrap
            textFormat: TextEdit.PlainText
            color: Theme.text
            selectionColor: Theme.accent
            selectedTextColor: Theme.accentText
            font.pixelSize: 15
            padding: 12
            background: Rectangle {
                radius: 10
                color: Theme.field
                border { width: words.activeFocus ? 1.5 : 0; color: Theme.accent }
            }
        }
    }
    buttons: [
        ActionButton {
            text: Words.of("app.cancel")
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "saveNote"
            kind: "main"
            text: Words.of("lock.save")
            enabled: words.text.trim() !== "" && !dialog.board.busy
            onClicked: dialog.board.saveNote(dialog.note, words.text.trim())
        }
    ]
}
