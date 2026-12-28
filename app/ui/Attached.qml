import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Shapes

// What goes along with the text that is being written: pictures and other files, side by side.
Item {
    id: strip

    // As from MessageModel.describeFiles.
    property var files: []
    readonly property int pictures: files.filter(file => file.picture).length
    signal removed(string path)
    signal cleared()
    signal moreChosen()

    objectName: "attached"
    implicitHeight: 104

    // Takes out the one that it lies on.
    component Remove: AbstractButton {
        id: remove
        anchors { right: parent.right; top: parent.top; margins: 4 }
        width: 20
        height: 20
        background: Rectangle {
            radius: 10
            color: "#99000000"
            border { width: remove.visualFocus ? 2 : 0; color: Theme.accent }
        }
        Icon {
            anchors.centerIn: parent
            name: "close"
            size: 11
            color: "#ffffff"
        }
        ToolTip.visible: hovered
        ToolTip.delay: 600
        ToolTip.text: text
    }

    Text {
        objectName: "attachedCount"
        anchors { left: parent.left; right: clear.left; verticalCenter: clear.verticalCenter }
        text: {
            const others = strip.files.length - strip.pictures;
            const pictures = Words.of("files.pictureCount", { count: strip.pictures });
            const files = Words.of("files.fileCount", { count: others });
            return others === 0 ? pictures : strip.pictures === 0 ? files : Words.of("files.both", { pictures: pictures, files: files });
        }
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: Theme.text
        font { pixelSize: 13; weight: Font.DemiBold }
    }
    IconButton {
        id: clear
        objectName: "removeAll"
        anchors.right: parent.right
        width: 26
        height: 26
        drawing: "close"
        drawingSize: 14
        text: Words.of("files.leaveAll")
        onClicked: strip.cleared()
    }
    ListView {
        id: list
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        height: 72
        orientation: ListView.Horizontal
        spacing: 8
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        model: strip.files
        onCountChanged: positionViewAtEnd()

        // A usual wheel only turns one way.
        WheelHandler {
            onWheel: event => {
                const step = event.angleDelta.y || event.angleDelta.x;
                const last = list.originX + Math.max(0, list.contentWidth - list.width);
                list.contentX = Math.max(list.originX, Math.min(last, list.contentX - step));
            }
        }
        delegate: Item {
            id: tile
            required property var modelData
            width: modelData.picture ? 72 : 230
            height: 72

            Rectangle {
                anchors.fill: parent
                radius: 10
                color: Theme.field
            }
            Loader {
                active: tile.modelData.picture
                anchors.fill: parent
                sourceComponent: Image {
                    readonly property real sharp: Screen.devicePixelRatio
                    source: tile.modelData.source + "?fill&radius=" + Math.round(10 * sharp)
                    sourceSize: Qt.size(Math.round(72 * sharp), Math.round(72 * sharp))
                }
            }
            Loader {
                active: !tile.modelData.picture
                anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                sourceComponent: FileCard {
                    title: tile.modelData.name
                    detail: tile.modelData.detail
                    room: 190
                }
            }
            Remove {
                objectName: tile.modelData.picture ? "removePicture" : "removeFile"
                text: Words.of(tile.modelData.picture ? "files.leavePicture" : "files.leaveFile")
                onClicked: strip.removed(tile.modelData.path)
            }
        }
        footer: Item {
            width: 80
            height: 72

            AbstractButton {
                id: more
                objectName: "addMore"
                x: 8
                width: 72
                height: 72
                text: Words.of("files.add")
                onClicked: strip.moreChosen()
                ToolTip.visible: hovered
                ToolTip.delay: 600
                ToolTip.text: text
                background: Shape {
                    ShapePath {
                        strokeColor: more.hovered || more.visualFocus ? Theme.accent : Theme.dim
                        strokeWidth: 1.5
                        strokeStyle: ShapePath.DashLine
                        dashPattern: [4, 3]
                        fillColor: "transparent"
                        PathRectangle { x: 1; y: 1; width: 70; height: 70; radius: 10 }
                    }
                }
                Icon {
                    anchors.centerIn: parent
                    name: "add"
                    color: more.hovered ? Theme.accent : Theme.dim
                }
            }
        }
    }
}
