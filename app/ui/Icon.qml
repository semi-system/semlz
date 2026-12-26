import QtQuick
import QtQuick.Shapes

// Line drawings on a grid of 24 by 24.
Item {
    id: icon

    property string name
    property color color: Theme.dim
    property real size: 22
    readonly property var paths: ({
        chat: "M6 4h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-7l-4 4v-4H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
        people: "M9 11a3.5 3.5 0 1 0 0-7a3.5 3.5 0 0 0 0 7zM2.5 20c0-4 2.5-6 6.5-6s6.5 2 6.5 6M16 4.3a3.5 3.5 0 0 1 0 6.4M18 14.5c2.3.7 3.5 2.5 3.5 5.5",
        code: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2.5v2.5H14zM18 18h2v2h-2z",
        phone: "M8 3h8a1.5 1.5 0 0 1 1.5 1.5v15A1.5 1.5 0 0 1 16 21H8a1.5 1.5 0 0 1-1.5-1.5v-15A1.5 1.5 0 0 1 8 3zM12 18v.1",
        warning: "M12 4l9 16H3zM12 10v4.5M12 17.2v.2",
        send: "M4 4.5L20.5 12L4 19.5L6.5 12z",
        down: "M5.5 9l6.5 6.5L18.5 9",
        left: "M14.5 5.5L8 12l6.5 6.5",
        refresh: "M19.5 13a7.7 7.7 0 1 1-2-6.2L20 9M20 4.5V9h-4.5",
        out: "M14 4H5v16h9M10 12h11M17 8l4 4l-4 4",
        close: "M6 6l12 12M18 6L6 18",
        tick: "M5 12.5l4.5 4.5L19 7.5"
    })

    implicitWidth: size
    implicitHeight: size

    Shape {
        width: 24
        height: 24
        scale: icon.size / 24
        transformOrigin: Item.TopLeft
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeColor: icon.color
            strokeWidth: 1.8
            fillColor: icon.name === "send" ? icon.color : "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: icon.paths[icon.name] ?? "" }
        }
    }
}
