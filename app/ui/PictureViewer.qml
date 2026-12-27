import QtQuick
import QtQuick.Controls.Basic

// One picture over the whole window, with the others of the conversation beside it.
Popup {
    id: viewer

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

    component Round: AbstractButton {
        id: round
        property string drawing
        width: 44
        height: 44
        background: Rectangle {
            radius: 22
            color: round.hovered || round.visualFocus ? "#4dffffff" : "#26ffffff"
        }
        Icon {
            anchors.centerIn: parent
            name: round.drawing
            color: "#ffffff"
        }
        HoverHandler { cursorShape: Qt.PointingHandCursor }
    }

    contentItem: Item {
        focus: true
        Keys.onLeftPressed: viewer.go(-1)
        Keys.onRightPressed: viewer.go(1)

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
        Row {
            anchors { right: parent.right; top: parent.top; margins: 16 }
            spacing: 10

            Round {
                objectName: "savePicture"
                drawing: "save"
                text: Words.of("picture.save")
                onClicked: viewer.saveChosen(viewer.picture.localId)
            }
            Round {
                objectName: "closeViewer"
                drawing: "close"
                text: Words.of("app.close")
                onClicked: viewer.close()
            }
        }
        Round {
            objectName: "previousPicture"
            visible: viewer.current > 0
            anchors { left: parent.left; leftMargin: 16; verticalCenter: parent.verticalCenter }
            drawing: "left"
            text: Words.of("picture.previous")
            onClicked: viewer.go(-1)
        }
        Round {
            objectName: "nextPicture"
            visible: viewer.current < viewer.pictures.length - 1
            anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
            drawing: "right"
            text: Words.of("picture.next")
            onClicked: viewer.go(1)
        }
    }
}
