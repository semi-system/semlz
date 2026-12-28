import QtQuick

// One picture in its own proportions, or several side by side.
Item {
    id: grid

    // As from MessageModel: `localId`, `source`, `otherwise` if there is another one, `width` and `height`.
    property var pictures: []
    property real room
    property bool sticker
    property bool video
    // The address of a moving picture, which plays right here, or empty.
    property string moving
    property MessageModel messages: null
    property string duration
    // While the pictures are being sent, otherwise negative.
    property real progress: -1
    signal stopChosen()
    signal opened(var localId)
    signal menuAsked(var localId, real x, real y)

    readonly property int gap: 4
    readonly property int columns: pictures.length === 1 ? 1 : pictures.length === 2 || pictures.length === 4 ? 2 : 3
    readonly property real tile: Math.min(columns === 2 ? 170 : 130, (room - gap * (columns - 1)) / columns)
    // The place is taken before the picture is there, so that nothing moves when it arrives.
    readonly property size single: {
        const picture = pictures[0];
        if (sticker)
            return Qt.size(130, 130);
        if (!picture?.width || !picture.height)
            return Qt.size(240, 240);
        const scale = Math.min(1, Math.min(room, 340) / picture.width, 360 / picture.height);
        return Qt.size(Math.max(110, Math.round(picture.width * scale)), Math.max(80, Math.round(picture.height * scale)));
    }

    implicitWidth: columns === 1 ? single.width : columns * tile + (columns - 1) * gap
    implicitHeight: columns === 1 ? single.height : Math.ceil(pictures.length / columns) * (tile + gap) - gap

    Repeater {
        model: grid.pictures

        Item {
            id: place
            required property var modelData
            required property int index

            x: (index % grid.columns) * (grid.tile + grid.gap)
            y: Math.floor(index / grid.columns) * (grid.tile + grid.gap)
            width: grid.columns === 1 ? grid.single.width : grid.tile
            height: grid.columns === 1 ? grid.single.height : grid.tile

            Rectangle {
                anchors.fill: parent
                visible: !grid.sticker && picture.status !== Image.Ready
                radius: 12
                color: Theme.field
            }
            Image {
                id: picture
                objectName: "picture"

                readonly property real sharp: Screen.devicePixelRatio
                property int attempt: 0
                // The first one could not be had.
                property bool makesDo: false
                readonly property string from: (makesDo ? place.modelData.otherwise : place.modelData.source) ?? ""

                anchors.fill: parent
                onStatusChanged: if (status === Image.Error && !makesDo && !grid.sticker && place.modelData.otherwise) makesDo = true
                source: from
                        ? from + (grid.sticker ? "?" : "?fill&radius=" + Math.round(12 * sharp)) + (attempt ? "&again=" + attempt : "")
                        : ""
                sourceSize: Qt.size(Math.round(width * sharp), Math.round(height * sharp))
                fillMode: grid.sticker ? Image.PreserveAspectFit : Image.Stretch
                // The first frame only stands in for the moving one.
                opacity: status === Image.Ready && !(sprite.item?.ready ?? false) ? 1 : 0
                Behavior on opacity { NumberAnimation { duration: 120 } }
            }
            Text {
                anchors.centerIn: parent
                width: parent.width - 16
                visible: picture.status === Image.Error && !grid.video
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: Words.of("picture.failedRetry")
                color: Theme.dim
                font.pixelSize: 12
            }
            Loader {
                id: sprite
                active: grid.sticker && (place.modelData.strip ?? "") !== ""
                anchors.fill: parent
                sourceComponent: MovingSticker {
                    source: place.modelData.strip
                    playing: Application.state === Qt.ApplicationActive && (first.running || over.hovered)
                    // On its own once, when it comes into view.
                    Timer {
                        id: first
                        running: true
                        interval: 5000
                    }
                }
            }
            HoverHandler {
                id: over
                enabled: grid.sticker
            }
            Loader {
                active: grid.moving !== "" && Application.state === Qt.ApplicationActive
                anchors.fill: parent
                sourceComponent: FilmView {
                    objectName: "moving"
                    messages: grid.messages
                    url: grid.moving
                    loops: true
                }
            }
            Rectangle {
                visible: grid.video
                anchors.centerIn: parent
                width: 48
                height: 48
                radius: 24
                color: "#99000000"

                Icon {
                    anchors.centerIn: parent
                    anchors.horizontalCenterOffset: 1
                    name: "play"
                    color: "#ffffff"
                }
            }
            Rectangle {
                visible: grid.video && grid.duration !== ""
                anchors { right: parent.right; bottom: parent.bottom; margins: 8 }
                width: length.implicitWidth + 12
                height: 20
                radius: 10
                color: "#99000000"

                Text {
                    id: length
                    anchors.centerIn: parent
                    text: grid.duration
                    color: "#ffffff"
                    font.pixelSize: 12
                }
            }
            HoverHandler {
                enabled: !grid.sticker
                cursorShape: Qt.PointingHandCursor
            }
            TapHandler {
                enabled: !grid.sticker
                onTapped: {
                    if (picture.status === Image.Error && !grid.video)
                        ++picture.attempt;
                    else
                        grid.opened(place.modelData.localId);
                }
            }
            TapHandler {
                acceptedButtons: Qt.RightButton
                onTapped: point => grid.menuAsked(place.modelData.localId, place.x + point.position.x, place.y + point.position.y)
            }
        }
    }

    Loader {
        active: grid.progress >= 0
        anchors.centerIn: parent
        sourceComponent: SendingRing {
            progress: grid.progress
            onClicked: grid.stopChosen()
        }
    }
}
