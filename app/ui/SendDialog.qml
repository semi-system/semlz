import QtQuick
import QtQuick.Controls.Basic

// What is about to be sent: pictures side by side, other files below, and some words.
Popup {
    id: dialog

    // As from MessageModel.describeFiles.
    property var files: []
    property string to
    readonly property var pictures: files.filter(file => file.picture)
    readonly property var others: files.filter(file => !file.picture)
    signal submitted(var paths, string words)
    signal moreChosen()

    function without(path) {
        files = files.filter(file => file.path !== path);
        if (files.length === 0)
            close();
    }

    objectName: "sendDialog"
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(440, parent ? parent.width - 40 : 440)
    padding: 20
    modal: true
    focus: true
    onOpened: words.forceActiveFocus()

    Overlay.modal: Rectangle { color: Theme.dark ? "#8c000000" : "#59000000" }
    background: Rectangle {
        radius: 16
        color: Theme.card
        border { width: 1; color: Theme.line }
    }

    contentItem: Column {
        spacing: 14

        Item {
            width: parent.width
            height: 30

            Text {
                objectName: "sendTitle"
                anchors { left: parent.left; right: close.left; verticalCenter: parent.verticalCenter }
                text: {
                    const pictures = Words.of("files.pictureCount", { count: dialog.pictures.length });
                    const files = Words.of("files.fileCount", { count: dialog.others.length });
                    const what = dialog.others.length === 0 ? pictures : dialog.pictures.length === 0 ? files
                                                                       : Words.of("files.both", { pictures: pictures, files: files });
                    return Words.of("files.sendTitle", { what: what, name: dialog.to });
                }
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font { pixelSize: 17; weight: Font.DemiBold }
            }
            IconButton {
                id: close
                anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                drawing: "close"
                text: Words.of("app.close")
                onClicked: dialog.close()
            }
        }
        Flickable {
            width: parent.width
            height: Math.min(contentHeight, 260)
            contentHeight: grid.height
            clip: true
            visible: dialog.pictures.length > 0
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}

            Flow {
                id: grid
                width: parent.width
                spacing: 8

                Repeater {
                    model: dialog.pictures

                    Item {
                        id: tile
                        required property var modelData
                        width: (grid.width - 3 * grid.spacing) / 4
                        height: width

                        Rectangle {
                            anchors.fill: parent
                            radius: 10
                            color: Theme.field
                        }
                        Image {
                            readonly property real sharp: Screen.devicePixelRatio
                            anchors.fill: parent
                            source: tile.modelData.source + "?fill&radius=" + Math.round(10 * sharp)
                            sourceSize: Qt.size(Math.round(width * sharp), Math.round(height * sharp))
                        }
                        AbstractButton {
                            objectName: "removePicture"
                            anchors { right: parent.right; top: parent.top; margins: 4 }
                            width: 22
                            height: 22
                            text: Words.of("files.leavePicture")
                            onClicked: dialog.without(tile.modelData.path)
                            background: Rectangle {
                                radius: 11
                                color: "#99000000"
                                border { width: parent.visualFocus ? 2 : 0; color: Theme.accent }
                            }
                            Icon {
                                anchors.centerIn: parent
                                name: "close"
                                size: 12
                                color: "#ffffff"
                            }
                        }
                    }
                }
            }
        }
        ListView {
            width: parent.width
            height: Math.min(contentHeight, 180)
            visible: dialog.others.length > 0
            clip: true
            spacing: 8
            boundsBehavior: Flickable.StopAtBounds
            model: dialog.others
            ScrollBar.vertical: ScrollBar {}

            delegate: Item {
                id: entry
                required property var modelData
                width: ListView.view.width
                height: 44

                FileCard {
                    width: parent.width - 44
                    title: entry.modelData.name
                    detail: entry.modelData.detail
                    room: width
                }
                IconButton {
                    objectName: "removeFile"
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    drawing: "trash"
                    text: Words.of("files.leaveFile")
                    onClicked: dialog.without(entry.modelData.path)
                }
            }
        }
        ActionButton {
            objectName: "addMore"
            kind: "link"
            text: Words.of("files.add")
            onClicked: dialog.moreChosen()
        }
        ScrollView {
            width: parent.width
            height: Math.min(110, Math.max(44, words.implicitHeight))

            TextArea {
                id: words
                objectName: "sendWords"
                placeholderText: Words.of("files.words")
                placeholderTextColor: Theme.dim
                textFormat: TextEdit.PlainText
                wrapMode: TextArea.Wrap
                color: Theme.text
                selectionColor: Theme.accent
                selectedTextColor: Theme.accentText
                font.pixelSize: 15
                padding: 12
                background: Rectangle { radius: 10; color: Theme.field }
                Keys.onPressed: event => {
                    if ((event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter) || event.modifiers & Qt.ShiftModifier)
                        return;
                    event.accepted = true;
                    if (inputMethodComposing)
                        Qt.inputMethod.commit();
                    else
                        send.clicked();
                }
            }
        }
        Row {
            anchors.right: parent.right
            spacing: 10

            ActionButton {
                text: Words.of("app.cancel")
                onClicked: dialog.close()
            }
            ActionButton {
                id: send
                objectName: "sendFiles"
                kind: "main"
                text: Words.of("app.send")
                onClicked: {
                    Qt.inputMethod.commit();
                    dialog.submitted(dialog.files.map(file => file.path), words.text);
                    dialog.close();
                }
            }
        }
    }
}
