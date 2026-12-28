import QtQuick
import QtQuick.Controls.Basic

// Makes, renames, colours and removes labels.
Question {
    id: dialog

    required property ConversationModel conversations
    readonly property var colors: ["#d93a3a", "#e0752d", "#c99a06", "#1f8a4c", "#1f9aa8", "#1f6fd6", "#7a4fd0", "#c2417f"]

    objectName: "labels"
    title: Words.of("labels.title")
    message: Words.of("labels.everywhere")

    component Dot: AbstractButton {
        id: dot
        property string color
        signal picked(string color)
        width: 34
        height: 34
        text: Words.of("labels.color")
        onPressed: turn.press()
        onClicked: if (turn.opens()) palette.open()
        Turn { id: turn; open: palette.visible }
        Rectangle {
            anchors.centerIn: parent
            width: 20
            height: 20
            radius: 10
            color: dot.color || Theme.dim
            border { width: dot.hovered || dot.visualFocus ? 2 : 0; color: Theme.text }
        }
        Popup {
            id: palette
            y: parent.height + 2
            padding: 8
            background: Rectangle { radius: 12; color: Theme.card; border { width: 1; color: Theme.line } }
            contentItem: Row {
                spacing: 4
                Repeater {
                    model: dialog.colors
                    AbstractButton {
                        id: choice
                        required property string modelData
                        objectName: "color " + modelData
                        width: 28
                        height: 28
                        text: modelData
                        onClicked: {
                            palette.close();
                            dot.picked(modelData);
                        }
                        Rectangle {
                            anchors.centerIn: parent
                            width: 22
                            height: 22
                            radius: 11
                            color: choice.modelData
                            border { width: choice.hovered || choice.visualFocus ? 2 : 0; color: Theme.text }
                        }
                    }
                }
            }
        }
    }

    Column {
        width: parent.width
        spacing: 8

        Repeater {
            model: dialog.conversations.labels

            Row {
                id: entry
                required property var modelData
                spacing: 8

                Dot {
                    anchors.verticalCenter: parent.verticalCenter
                    color: entry.modelData.color
                    onPicked: color => dialog.conversations.saveLabel(entry.modelData.id, entry.modelData.name, color)
                }
                TextInputField {
                    objectName: "label name " + entry.modelData.id
                    width: dialog.availableWidth - 42 - remove.width - 8
                    implicitHeight: 38
                    text: entry.modelData.name
                    maximumLength: 40
                    onEditingFinished: {
                        if (text.trim() === "")
                            text = entry.modelData.name;
                        else if (text.trim() !== entry.modelData.name)
                            dialog.conversations.saveLabel(entry.modelData.id, text, entry.modelData.color);
                    }
                }
                SureButton {
                    id: remove
                    objectName: "remove label " + entry.modelData.id
                    anchors.verticalCenter: parent.verticalCenter
                    text: Words.of("labels.remove")
                    onConfirmed: dialog.conversations.removeLabel(entry.modelData.id)
                }
            }
        }
        Row {
            spacing: 8

            Dot {
                id: fresh
                anchors.verticalCenter: parent.verticalCenter
                color: dialog.colors[dialog.conversations.labels.length % dialog.colors.length]
                onPicked: color => fresh.color = color
            }
            TextInputField {
                id: name
                objectName: "newLabel"
                width: dialog.availableWidth - 42 - add.width - 8
                implicitHeight: 38
                placeholderText: Words.of("labels.new")
                maximumLength: 40
                onAccepted: add.clicked()
            }
            ActionButton {
                id: add
                objectName: "addLabel"
                implicitHeight: 38
                kind: "main"
                text: Words.of("labels.add")
                enabled: name.text.trim() !== ""
                onClicked: {
                    if (!enabled)
                        return;
                    dialog.conversations.saveLabel(0, name.text, fresh.color);
                    name.clear();
                    fresh.color = Qt.binding(() => dialog.colors[dialog.conversations.labels.length % dialog.colors.length]);
                }
            }
        }
    }
    buttons: ActionButton {
        objectName: "closeLabels"
        text: Words.of("app.close")
        onClicked: dialog.close()
    }
}
