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
    // A smaller one that is shown if this cannot be had: `otherwise` in the picture.
    property bool makesDo
    readonly property string shown: (makesDo ? picture?.otherwise : picture?.source) ?? ""
    onCurrentChanged: makesDo = false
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
                written.copy();
            else if (event.matches(StandardKey.SelectAll))
                written.pickAll();
            else
                return;
            event.accepted = true;
        }

        PictureText {
            id: written
            messages: viewer.keeper
            automatic: Preferences.readPictures
            source: viewer.shown
        }

        // Here and below, only for itself. Otherwise what lies under the popup is clicked as well.
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: viewer.close() }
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
                source: viewer.shown
                onStatusChanged: if (status === Image.Error && !viewer.makesDo && viewer.picture?.otherwise) viewer.makesDo = true
                sourceSize: Qt.size(Math.round(viewer.width * sharp * detail), Math.round(viewer.height * sharp * detail))
                retainWhileLoading: true
                fillMode: Image.PreserveAspectFit

                TapHandler { onDoubleTapped: viewer.zoom = viewer.zoom > 1 ? 1 : 2 }

                Letters {
                    anchors.fill: parent
                    letters: written
                    onMenuWanted: (x, y) => {
                        const at = mapToItem(viewer.contentItem, x, y);
                        menu.x = Math.min(at.x, viewer.width - menu.width - 8);
                        menu.y = Math.min(at.y, viewer.height - menu.height - 8);
                        menu.open();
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
                { name: "copyWords", icon: "copy", text: Words.of("message.copy"), run: written.copy },
                { name: "pickAll", icon: "format", text: Words.of("picture.pickAll"), run: written.pickAll }
            ]
        }
        Row {
            anchors { right: parent.right; top: parent.top; margins: 16 }
            spacing: 10

            Text {
                objectName: "reading"
                visible: written.busy || written.isRead
                height: parent.height
                verticalAlignment: Text.AlignVCenter
                text: written.busy ? Words.of("picture.reading") : written.hasWords ? Words.of("picture.howToMark") : Words.of("picture.noText")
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
                enabled: !written.busy && !written.isRead
                opacity: enabled || lit ? 1 : 0.5
                lit: written.hasWords
                letters: "OCR"
                text: Words.of("picture.read")
                onClicked: {
                    written.read();
                    viewer.contentItem.forceActiveFocus(); // The keys go on belonging to the picture.
                }
            }
            OverlayButton {
                objectName: "copyPicture"
                drawing: "copy"
                text: Words.of("message.copyPicture")
                onClicked: viewer.keeper.copyShown(viewer.shown)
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
