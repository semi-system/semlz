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

        Item {
            id: page
            // What was used lately stays as it is while the panel is open, or it would move under the pointer.
            readonly property var groups: [
                { name: "emoji.recent", all: lately },
                // The service's own come before the others, as soon as there are pictures of them.
                { name: "emoji.own", all: FaceSheet.ready ? FaceSheet.signs : [] },
                ...Emoji.groups
            ].map(group => ({ name: group.name, all: group.all.filter(face => FaceSheet.sourceOf(face) || !page.isSigns(face) && FaceSheet.canDraw(face)) }))
             .filter(group => group.all.length > 0)
            property var lately: []
            Component.onCompleted: lately = Preferences.recentFaces

            function isSigns(face) {
                return FaceSheet.signs.includes(face);
            }
            function choose(face) {
                Preferences.recentFaces = [face, ...Preferences.recentFaces.filter(other => other !== face)].slice(0, 18);
                if (isSigns(face))
                    panel.signsChosen(face);
                else
                    panel.emojiChosen(face);
            }

            ListView {
                id: faces
                objectName: "emoji"
                anchors { left: parent.left; right: parent.right; top: parent.top; bottom: jumps.top }
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: page.groups
                leftMargin: 12
                ScrollBar.vertical: SmoothBar {}

                delegate: Column {
                    id: group
                    required property var modelData
                    width: ListView.view.width - 24

                    Text {
                        height: 30
                        verticalAlignment: Text.AlignVCenter
                        text: Words.of(group.modelData.name)
                        color: Theme.dim
                        font.pixelSize: 13
                    }
                    Flow {
                        width: parent.width

                        Repeater {
                            model: group.modelData.all

                            AbstractButton {
                                id: face
                                required property string modelData
                                objectName: (group.modelData.name === "emoji.recent" ? "recent " : "emoji ") + modelData
                                width: 39
                                height: 39
                                text: modelData
                                onClicked: page.choose(modelData)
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
            Rectangle {
                anchors { left: parent.left; right: parent.right; bottom: jumps.top }
                height: 1
                color: Theme.line
            }
            Row {
                id: jumps
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 8; rightMargin: 8 }
                height: 46

                Repeater {
                    model: page.groups

                    AbstractButton {
                        id: jump
                        required property var modelData
                        required property int index
                        objectName: "jump " + modelData.name
                        y: 5
                        width: jumps.width / page.groups.length
                        height: 36
                        text: Words.of(modelData.name)
                        onClicked: faces.positionViewAtIndex(index, ListView.Beginning)
                        background: Rectangle {
                            radius: 9
                            color: jump.hovered || jump.visualFocus ? Theme.hover : "transparent"
                        }
                        contentItem: Item {
                            Icon {
                                anchors.centerIn: parent
                                visible: jump.modelData.name === "emoji.recent"
                                name: "clock"
                                size: 20
                                color: Theme.dim
                            }
                            FaceMark {
                                anchors.centerIn: parent
                                visible: jump.modelData.name !== "emoji.recent"
                                face: jump.modelData.all[0]
                                size: 20
                            }
                        }
                        ToolTip.visible: hovered
                        ToolTip.delay: 600
                        ToolTip.text: text
                    }
                }
            }
        }
    }
}
