import QtQuick
import QtQuick.Controls.Basic

// Makes, changes and removes prepared texts.
Question {
    id: dialog

    required property QuickMessages quick
    // The one being changed, or 0 for a new one.
    property var editing: 0
    property string problem
    readonly property bool ready: !quick.busy && /^\S+$/.test(word.text.trim()) && words.text.trim() !== ""

    function edit(message) {
        editing = message?.id ?? 0;
        word.text = message?.keyword ?? "";
        words.text = message?.text ?? "";
        problem = "";
        word.forceActiveFocus();
    }

    objectName: "quickDialog"
    title: Words.of("quick.title")
    message: Words.of("quick.explained")
    onOpened: {
        quick.load();
        word.forceActiveFocus();
    }

    Connections {
        target: dialog.quick
        // What is being written stays if another one was removed.
        function onSaved() {
            if (dialog.saving)
                dialog.edit(null);
            dialog.saving = false;
        }
        function onFailed() {
            dialog.saving = false;
            dialog.problem = Words.of("quick.failed");
        }
    }
    property bool saving

    Column {
        width: parent.width
        spacing: 10

        ListView {
            id: list
            width: parent.width
            height: Math.min(contentHeight, 190)
            clip: true
            spacing: 2
            model: dialog.quick.all
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: SmoothBar {}

            delegate: Rectangle {
                id: entry
                required property var modelData
                width: ListView.view.width
                height: 48
                radius: 9
                color: dialog.editing === modelData.id ? Theme.selected : hover.hovered ? Theme.hover : "transparent"

                HoverHandler { id: hover }
                TapHandler { onTapped: dialog.edit(entry.modelData) }
                Column {
                    anchors { left: parent.left; leftMargin: 10; right: remove.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    spacing: 2
                    Text {
                        objectName: "quick entry " + entry.modelData.keyword
                        width: parent.width
                        text: "/" + entry.modelData.keyword
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.accent
                        font { pixelSize: 13; weight: Font.DemiBold }
                    }
                    Text {
                        width: parent.width
                        text: entry.modelData.text.replace(/\s+/g, " ")
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.text
                        font.pixelSize: 13
                    }
                }
                SureButton {
                    id: remove
                    objectName: "remove quick " + entry.modelData.keyword
                    anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }
                    enabled: !dialog.quick.busy
                    text: Words.of("quick.remove")
                    onConfirmed: {
                        if (dialog.editing === entry.modelData.id)
                            dialog.edit(null);
                        dialog.quick.remove(entry.modelData.id);
                    }
                }
            }
        }
        TextInputField {
            id: word
            objectName: "quickWord"
            width: parent.width
            implicitHeight: 40
            maximumLength: 20
            wrong: /\s/.test(text.trim())
            placeholderText: Words.of("quick.word")
            Accessible.name: placeholderText
        }
        ScrollView {
            width: parent.width
            height: 90
            TextArea {
                id: words
                objectName: "quickText"
                placeholderText: Words.of("quick.text")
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
        Text {
            objectName: "quickProblem"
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
            objectName: "closeQuick"
            text: Words.of("app.close")
            onClicked: dialog.close()
        },
        ActionButton {
            visible: dialog.editing !== 0
            text: Words.of("quick.new")
            onClicked: dialog.edit(null)
        },
        ActionButton {
            objectName: "saveQuick"
            kind: "main"
            text: Words.of(dialog.editing === 0 ? "labels.add" : "lock.save")
            enabled: dialog.ready
            onClicked: {
                dialog.problem = "";
                dialog.saving = true;
                dialog.quick.save(dialog.editing, word.text, words.text);
            }
        }
    ]
}
