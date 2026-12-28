import QtQuick
import QtQuick.Controls.Basic

// One picture over the whole window, with the others of the conversation beside it.
Popup {
    id: viewer

    required property MessageModel keeper
    // As from MessageModel.allPictures, oldest first.
    required property var pictures
    property int current: 0
    property real zoom: 1
    readonly property var picture: pictures[current]
    signal saveChosen(var localId)

    function go(step) {
        const next = current + step;
        if (next < 0 || next >= pictures.length)
            return;
        zoom = 1;
        current = next;
    }

    objectName: "viewer"
    parent: Overlay.overlay
    width: parent?.width ?? 0
    height: parent?.height ?? 0
    padding: 0
    modal: true
    focus: true
    background: Rectangle { color: "#f2101214" }

    contentItem: Item {
        focus: true
        Keys.onLeftPressed: viewer.go(-1)
        Keys.onRightPressed: viewer.go(1)
        Keys.onPressed: event => {
            if (event.matches(StandardKey.Copy))
                letters.copy();
            else if (event.matches(StandardKey.SelectAll))
                letters.pickAll();
            else
                return;
            event.accepted = true;
        }

        PictureText {
            id: letters
            messages: viewer.keeper
            automatic: Preferences.readPictures
            source: viewer.picture?.source ?? ""
        }

        TapHandler { onTapped: viewer.close() }
        Flickable {
            id: view
            anchors { fill: parent; margins: viewer.zoom > 1 ? 0 : 56 }
            contentWidth: Math.max(width, image.width)
            contentHeight: Math.max(height, image.height)
            interactive: viewer.zoom > 1
            boundsBehavior: Flickable.StopAtBounds

            Image {
                id: image
                objectName: "viewed"

                readonly property real sharp: Screen.devicePixelRatio
                // In steps, so that turning the wheel does not decode at every notch.
                readonly property int detail: viewer.zoom > 2 ? 4 : viewer.zoom > 1 ? 2 : 1
                readonly property real natural: Math.min(1, view.width * sharp * detail / Math.max(1, implicitWidth), view.height * sharp * detail / Math.max(1, implicitHeight))

                anchors.centerIn: parent
                width: implicitWidth / sharp / detail * natural * viewer.zoom
                height: implicitHeight / sharp / detail * natural * viewer.zoom
                source: viewer.picture?.source ?? ""
                sourceSize: Qt.size(Math.round(viewer.width * sharp * detail), Math.round(viewer.height * sharp * detail))
                retainWhileLoading: true
                fillMode: Image.PreserveAspectFit

                TapHandler { onDoubleTapped: viewer.zoom = viewer.zoom > 1 ? 1 : 2 }

                Repeater {
                    model: letters.picked

                    Rectangle {
                        required property rect modelData
                        objectName: "pickedWords"
                        x: modelData.x * image.width - 1
                        y: modelData.y * image.height - 1
                        width: modelData.width * image.width + 2
                        height: modelData.height * image.height + 2
                        color: Theme.accent
                        opacity: 0.35
                    }
                }
                // Words can be marked like in a text. Everything beside them belongs to the picture.
                MouseArea {
                    id: pointer
                    objectName: "letters"

                    property bool picking
                    readonly property point place: Qt.point(mouseX / width, mouseY / height)

                    anchors.fill: parent
                    enabled: letters.hasWords
                    hoverEnabled: true
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    cursorShape: picking || (containsMouse && letters.isWord(place)) ? Qt.IBeamCursor : Qt.ArrowCursor
                    preventStealing: picking
                    onPressed: mouse => {
                        if (mouse.button === Qt.RightButton) {
                            if (!letters.isPicked(place) && letters.isWord(place))
                                letters.pickWord(place);
                            mouse.accepted = letters.picked.length > 0;
                            if (mouse.accepted) {
                                const at = mapToItem(viewer.contentItem, mouse.x, mouse.y);
                                menu.x = Math.min(at.x, viewer.width - menu.width - 8);
                                menu.y = Math.min(at.y, viewer.height - menu.height - 8);
                                menu.open();
                            }
                            return;
                        }
                        picking = letters.isWord(place);
                        // The first click beside the words only takes the marks away.
                        mouse.accepted = picking || letters.picked.length > 0;
                        letters.clear();
                        if (picking)
                            letters.begin(place);
                    }
                    onPositionChanged: if (picking) letters.extend(place)
                    onReleased: picking = false
                    onCanceled: picking = false
                    onDoubleClicked: mouse => {
                        mouse.accepted = letters.isWord(place);
                        if (mouse.accepted)
                            letters.pickWord(place);
                    }
                }
            }
        }
        WheelHandler {
            onWheel: event => viewer.zoom = Math.max(1, Math.min(4, viewer.zoom * (event.angleDelta.y > 0 ? 1.2 : 1 / 1.2)))
        }
        Text {
            anchors.centerIn: parent
            visible: image.status !== Image.Ready && image.implicitWidth === 0
            text: image.status === Image.Error ? Words.of("picture.failed") : Words.of("app.loading")
            color: "#ffffff"
            font.pixelSize: 15
        }
        Text {
            anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 20 }
            visible: viewer.pictures.length > 1
            text: (viewer.current + 1) + " / " + viewer.pictures.length
            color: "#ffffff"
            font.pixelSize: 14
        }
        PopupMenu {
            id: menu
            actions: [
                { name: "copyWords", icon: "copy", text: Words.of("message.copy"), run: letters.copy },
                { name: "pickAll", icon: "format", text: Words.of("picture.pickAll"), run: letters.pickAll }
            ]
        }
        Row {
            anchors { right: parent.right; top: parent.top; margins: 16 }
            spacing: 10

            Text {
                objectName: "reading"
                visible: letters.busy || letters.isRead
                height: parent.height
                verticalAlignment: Text.AlignVCenter
                text: letters.busy ? Words.of("picture.reading") : letters.hasWords ? Words.of("picture.howToMark") : Words.of("picture.noText")
                color: "#ffffff"
                font.pixelSize: 14
            }
            Segmented {
                objectName: "readingMode"
                height: 44
                radius: 22
                options: [{ value: true, text: Words.of("picture.read.automatic") }, { value: false, text: Words.of("picture.read.manual") }]
                value: Preferences.readPictures
                onChosen: value => {
                    Preferences.readPictures = value;
                    viewer.contentItem.forceActiveFocus();
                }
            }
            OverlayButton {
                objectName: "readPicture"
                enabled: !letters.busy && !letters.isRead
                opacity: enabled || lit ? 1 : 0.5
                lit: letters.hasWords
                letters: "OCR"
                text: Words.of("picture.read")
                onClicked: {
                    letters.read();
                    viewer.contentItem.forceActiveFocus(); // The keys go on belonging to the picture.
                }
            }
            OverlayButton {
                objectName: "savePicture"
                drawing: "save"
                text: Words.of("picture.save")
                onClicked: viewer.saveChosen(viewer.picture.localId)
            }
            OverlayButton {
                objectName: "closeViewer"
                drawing: "close"
                text: Words.of("app.close")
                onClicked: viewer.close()
            }
        }
        OverlayButton {
            objectName: "previousPicture"
            visible: viewer.current > 0
            anchors { left: parent.left; leftMargin: 16; verticalCenter: parent.verticalCenter }
            drawing: "left"
            text: Words.of("picture.previous")
            onClicked: viewer.go(-1)
        }
        OverlayButton {
            objectName: "nextPicture"
            visible: viewer.current < viewer.pictures.length - 1
            anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
            drawing: "right"
            text: Words.of("picture.next")
            onClicked: viewer.go(1)
        }
    }
}
