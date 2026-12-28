import QtQuick
import QtQuick.Controls.Basic
import "Emoji.js" as Emoji

// Stickers, moving pictures and emoji, above the field for text.
Popup {
    id: panel

    required property MessageModel messages
    // "stickers", "gifs" or "emoji".
    property string section: "stickers"
    signal emojiChosen(string emoji)
    // One of the service's own, by the signs that stand for it.
    signal signsChosen(string signs)

    objectName: "stickerPanel"
    width: 380
    height: 400
    padding: 0
    focus: true
    background: Rectangle {
        radius: 14
        color: Theme.card
        border { width: 1; color: Theme.line }
    }

    component Tab: AbstractButton {
        id: tab
        property string target
        readonly property bool here: panel.section === target
        objectName: "tab-" + target
        height: 40
        width: label.implicitWidth + 20
        onClicked: panel.section = target
        contentItem: Text {
            id: label
            text: tab.text
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            color: tab.here ? Theme.accent : Theme.dim
            font { pixelSize: 14; weight: tab.here ? Font.DemiBold : Font.Normal; underline: tab.visualFocus }
        }
    }

    contentItem: Item {
        Row {
            id: tabs
            x: 8
            y: 4

            Tab {
                target: "stickers"
                text: Words.of("stickers.title")
            }
            Tab {
                target: "gifs"
                text: Words.of("gifs.title")
            }
            Tab {
                target: "emoji"
                text: Words.of("composer.emoji")
            }
        }
        Loader {
            anchors { left: parent.left; right: parent.right; top: tabs.bottom; bottom: parent.bottom }
            sourceComponent: ({ emoji: emoji, gifs: gifs })[panel.section] ?? stickers
        }
    }

    Component {
        id: stickers

        Item {
            StickerPicker {
                id: picker
                messages: panel.messages
            }
            TextInputField {
                id: search
                objectName: "stickerSearch"
                anchors { left: parent.left; right: parent.right; leftMargin: 14; rightMargin: 14 }
                implicitHeight: 36
                placeholderText: Words.of("stickers.search")
                Accessible.name: placeholderText
                onTextEdited: later.restart()

                // Not at every letter.
                Timer {
                    id: later
                    interval: 350
                    onTriggered: picker.search(search.text)
                }
            }
            GridView {
                id: grid
                objectName: "stickers"
                anchors { left: parent.left; right: parent.right; leftMargin: 10; rightMargin: 4; top: search.bottom; topMargin: 8; bottom: packs.top }
                clip: true
                cellWidth: Math.floor((width - 6) / 4)
                cellHeight: cellWidth
                boundsBehavior: Flickable.StopAtBounds
                model: picker.stickers
                ScrollBar.vertical: SmoothBar {}

                delegate: AbstractButton {
                    id: cell
                    required property var modelData
                    required property int index
                    objectName: "sticker"
                    width: GridView.view.cellWidth
                    height: GridView.view.cellHeight
                    text: Words.of("stickers.send")
                    onClicked: {
                        picker.send(index);
                        panel.close();
                    }
                    background: Rectangle {
                        radius: 10
                        color: cell.hovered || cell.visualFocus ? Theme.hover : "transparent"
                    }

                    Image {
                        readonly property int side: Math.round(width * Screen.devicePixelRatio)
                        anchors { fill: parent; margins: 8 }
                        source: cell.modelData.source
                        sourceSize: Qt.size(side, side)
                        fillMode: Image.PreserveAspectFit
                        opacity: moving.item?.ready ? 0 : 1
                    }
                    Loader {
                        id: moving
                        active: cell.hovered || cell.visualFocus
                        anchors { fill: parent; margins: 8 }
                        sourceComponent: MovingSticker {
                            source: cell.modelData.strip
                        }
                    }
                }
            }
            Text {
                anchors.centerIn: grid
                width: parent.width - 60
                visible: grid.count === 0 && !picker.loading
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: picker.failed ? Words.of("stickers.failed")
                      : search.text.trim() ? Words.of("stickers.notFound")
                      : Words.of("stickers.none")
                color: Theme.dim
                font.pixelSize: 14
                lineHeight: 1.2
            }
            Rectangle {
                anchors { left: parent.left; right: parent.right; bottom: packs.top }
                height: 1
                color: Theme.line
            }
            ListView {
                id: packs
                objectName: "packs"
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 8; rightMargin: 8 }
                height: 52
                orientation: ListView.Horizontal
                clip: true
                spacing: 4
                boundsBehavior: Flickable.StopAtBounds
                model: picker.packs

                header: IconButton {
                    y: 7
                    width: 38
                    height: 38
                    drawing: "clock"
                    text: Words.of("stickers.recent")
                    ink: picker.pack === 0 ? Theme.accent : Theme.dim
                    onClicked: {
                        search.clear();
                        picker.showRecent();
                    }
                }
                delegate: AbstractButton {
                    id: pack
                    required property var modelData
                    objectName: "pack-" + modelData.id
                    y: 7
                    width: 38
                    height: 38
                    text: modelData.name
                    onClicked: {
                        search.clear();
                        picker.showPack(modelData.id);
                    }
                    background: Rectangle {
                        radius: 9
                        color: picker.pack === pack.modelData.id ? Theme.selected : pack.hovered || pack.visualFocus ? Theme.hover : "transparent"
                    }
                    ToolTip.visible: hovered
                    ToolTip.delay: 600
                    ToolTip.text: text

                    Avatar {
                        anchors { fill: parent; margins: 5 }
                        name: pack.text
                        source: pack.modelData.source
                    }
                }
                WheelHandler {
                    onWheel: event => packs.contentX = Math.max(packs.originX, Math.min(packs.originX + packs.contentWidth - packs.width, packs.contentX - event.angleDelta.y))
                }
            }
        }
    }
    Component {
        id: gifs

        GifPage {
            messages: panel.messages
            onSent: panel.close()
        }
    }
    Component {
        id: emoji

        ListView {
            objectName: "emoji"
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            // The service's own come first, as soon as there are pictures of them.
            model: [...(FaceSheet.ready ? [{ name: "Zalo", all: FaceSheet.signs, signs: true }] : []), ...Emoji.groups]
            leftMargin: 12
            ScrollBar.vertical: SmoothBar {}

            delegate: Column {
                id: group
                required property var modelData
                width: ListView.view.width - 24

                Text {
                    height: 30
                    verticalAlignment: Text.AlignVCenter
                    text: group.modelData.name
                    color: Theme.dim
                    font.pixelSize: 13
                }
                Flow {
                    width: parent.width

                    Repeater {
                        model: group.modelData.signs ? group.modelData.all : group.modelData.all.filter(face => FaceSheet.ready && FaceSheet.sourceOf(face) || FaceSheet.canDraw(face))

                        AbstractButton {
                            id: face
                            required property string modelData
                            objectName: "emoji " + modelData
                            width: 39
                            height: 39
                            text: modelData
                            onClicked: group.modelData.signs ? panel.signsChosen(modelData) : panel.emojiChosen(modelData)
                            background: Rectangle {
                                radius: 9
                                color: face.hovered || face.visualFocus ? Theme.hover : "transparent"
                            }
                            contentItem: Item {
                                FaceMark {
                                    anchors.centerIn: parent
                                    face: face.text
                                    size: source ? 26 : 22
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
