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
    // Clockwise, in quarters. Only for looking and copying: the picture itself stays as it is.
    property int turns: 0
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
        turns = 0;
        current = next;
    }
    function enlarge(times) {
        zoom = Math.max(1, Math.min(4, zoom * times));
    }
    function copy() {
        keeper.copyShown(shown, turns);
    }
    function openMenu(x, y) {
        menu.x = Math.min(x, width - menu.width - 8);
        menu.y = Math.min(y, height - menu.height - 8);
        menu.open();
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
                written.picked.length > 0 ? written.copy() : viewer.copy();
            else if (event.matches(StandardKey.ZoomIn) || event.key === Qt.Key_Equal)
                viewer.enlarge(1.5);
            else if (event.matches(StandardKey.ZoomOut))
                viewer.enlarge(1 / 1.5);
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
        TapHandler {
            acceptedButtons: Qt.RightButton
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: point => viewer.openMenu(point.position.x, point.position.y)
        }
        Flickable {
            id: view
            anchors { fill: parent; margins: viewer.zoom > 1 ? 0 : 56; bottomMargin: viewer.zoom > 1 ? 0 : 76 }
            contentWidth: Math.max(width, image.sideways ? image.height : image.width)
            contentHeight: Math.max(height, image.sideways ? image.width : image.height)
            interactive: viewer.zoom > 1
            boundsBehavior: Flickable.StopAtBounds

            Image {
                id: image
                objectName: "viewed"

                readonly property real sharp: Screen.devicePixelRatio
                // In steps, so that turning the wheel does not decode at every notch.
                readonly property int detail: viewer.zoom > 2 ? 4 : viewer.zoom > 1 ? 2 : 1
                readonly property bool sideways: viewer.turns % 2 !== 0
                // Whatever the detail: a small picture has no more of it to give, and a large one is held by the window.
                readonly property real natural: Math.min(1, view.width * sharp / Math.max(1, sideways ? implicitHeight : implicitWidth),
                                                         view.height * sharp / Math.max(1, sideways ? implicitWidth : implicitHeight))

                anchors.centerIn: parent
                rotation: viewer.turns * 90
                width: implicitWidth / sharp * natural * viewer.zoom
                height: implicitHeight / sharp * natural * viewer.zoom
                source: viewer.shown
                onStatusChanged: if (status === Image.Error && !viewer.makesDo && viewer.picture?.otherwise) viewer.makesDo = true
                sourceSize: Qt.size(Math.round((sideways ? viewer.height : viewer.width) * sharp * detail),
                                    Math.round((sideways ? viewer.width : viewer.height) * sharp * detail))
                retainWhileLoading: true
                fillMode: Image.PreserveAspectFit

                TapHandler { onDoubleTapped: viewer.zoom = viewer.zoom > 1 ? 1 : 2 }

                Letters {
                    anchors.fill: parent
                    letters: written
                    onMenuWanted: (x, y) => {
                        const at = mapToItem(viewer.contentItem, x, y);
                        viewer.openMenu(at.x, at.y);
                    }
                }
            }
        }
        WheelHandler {
            onWheel: event => viewer.enlarge(event.angleDelta.y > 0 ? 1.2 : 1 / 1.2)
        }
        Text {
            anchors.centerIn: parent
            visible: image.status !== Image.Ready && image.implicitWidth === 0
            text: image.status === Image.Error ? Words.of("picture.failed") : Words.of("app.loading")
            color: "#ffffff"
            font.pixelSize: 15
        }
        Row {
            objectName: "pictureTools"
            anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 16 }
            spacing: 10

            // So that the keys go on belonging to the picture.
            component Tool: OverlayButton { focusPolicy: Qt.TabFocus }

            Tool {
                objectName: "turnLeft"
                drawing: "turnLeft"
                text: Words.of("picture.turnLeft")
                onClicked: viewer.turns = (viewer.turns + 3) % 4
            }
            Tool {
                objectName: "turnRight"
                drawing: "turnRight"
                text: Words.of("picture.turnRight")
                onClicked: viewer.turns = (viewer.turns + 1) % 4
            }
            Tool {
                objectName: "zoomOut"
                enabled: viewer.zoom > 1
                opacity: enabled ? 1 : 0.5
                drawing: "zoomOut"
                text: Words.of("picture.zoomOut")
                onClicked: viewer.enlarge(1 / 1.5)
            }
            Tool {
                objectName: "zoomIn"
                enabled: viewer.zoom < 4
                opacity: enabled ? 1 : 0.5
                drawing: "zoomIn"
                text: Words.of("picture.zoomIn")
                onClicked: viewer.enlarge(1.5)
            }
            Text {
                height: 44
                leftPadding: 6
                verticalAlignment: Text.AlignVCenter
                visible: viewer.pictures.length > 1
                text: (viewer.current + 1) + " / " + viewer.pictures.length
                color: "#ffffff"
                font.pixelSize: 14
            }
        }
        PopupMenu {
            id: menu
            actions: [
                { name: "copyWords", icon: "copy", text: Words.of("message.copy"), shown: written.picked.length > 0, run: written.copy },
                { name: "pickAll", icon: "format", text: Words.of("picture.pickAll"), shown: written.hasWords, run: written.pickAll },
                { name: "copyPicture", icon: "image", text: Words.of("message.copyPicture"), shown: true, run: viewer.copy }
            ].filter(action => action.shown)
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
                onClicked: viewer.copy()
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
