import QtQuick
import QtQuick.Shapes
import QtQuick.Controls.Basic

// How far a file has got, around a button that stops it.
AbstractButton {
    id: ring

    // Between 0 and 1.
    property real progress

    objectName: "stopSending"
    implicitWidth: 44
    implicitHeight: 44
    text: Words.of("files.stop")
    background: Rectangle {
        radius: width / 2
        color: "#99000000"
    }
    HoverHandler { cursorShape: Qt.PointingHandCursor }

    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeColor: "#ffffff"
            strokeWidth: 3
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap

            PathAngleArc {
                centerX: ring.width / 2
                centerY: ring.height / 2
                radiusX: ring.width / 2 - 4
                radiusY: radiusX
                startAngle: -90
                // Something is seen from the start.
                sweepAngle: 360 * Math.max(0.03, ring.progress)
            }
        }
    }
    Icon {
        anchors.centerIn: parent
        name: "close"
        size: 14
        color: "#ffffff"
    }
}
