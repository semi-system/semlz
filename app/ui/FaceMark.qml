import QtQuick

// A face as the official clients draw it, or as a font of the system does.
Item {
    id: mark

    // The face itself, which stands in for the picture.
    property string face
    // The signs that the service writes for it, if there are any.
    property string signs
    property real size: 22
    readonly property string source: FaceSheet.ready ? FaceSheet.sourceOf(signs || face) || FaceSheet.sourceOf(face) : ""
    readonly property int side: Math.round(size * Screen.devicePixelRatio)

    implicitWidth: source ? size : letter.implicitWidth
    implicitHeight: source ? size : letter.implicitHeight

    Image {
        anchors.centerIn: parent
        visible: mark.source !== ""
        width: mark.size
        height: mark.size
        source: mark.source
        sourceSize: Qt.size(mark.side, mark.side)
    }
    Text {
        id: letter
        anchors.centerIn: parent
        visible: mark.source === ""
        text: mark.face
        font.pixelSize: mark.size
    }
}
