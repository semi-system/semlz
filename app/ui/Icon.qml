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
        right: "M9.500 5.500L16 12l-6.500 6.500",
        save: "M12 4v11M7 10.500l5 5l5-5M4.500 19.500h15",
        refresh: "M19.5 13a7.7 7.7 0 1 1-2-6.2L20 9M20 4.5V9h-4.5",
        out: "M14 4H5v16h9M10 12h11M17 8l4 4l-4 4",
        close: "M6 6l12 12M18 6L6 18",
        tick: "M5 12.5l4.5 4.5L19 7.5",
        file: "M7 3h7l5 5v11.5a1.5 1.5 0 0 1-1.5 1.5h-10.500a1.5 1.5 0 0 1-1.5-1.5v-15A1.5 1.5 0 0 1 7 3zM14 3v5h5",
        play: "M8 5l11 7l-11 7z",
        pause: "M8 5v14M16 5v14",
        film: "M4 5h16v14H4zM8 5v14M16 5v14M4 9.500h4M4 14.500h4M16 9.500h4M16 14.500h4",
        link: "M10 14a4 4 0 0 0 6 .5l3-3a4 4 0 0 0-5.700-5.700l-1.300 1.300M14 10a4 4 0 0 0-6-.5l-3 3a4 4 0 0 0 5.700 5.700l1.300-1.300",
        reply: "M9.500 6L4 11.500L9.500 17M4 11.500h9.500a6.500 6.500 0 0 1 6.500 6.500",
        format: "M4 18L9 6L14 18M5.800 14h6.400M15.500 18h5M18 10v8M15.500 10h5",
        forward: "M14.500 6L20 11.500L14.500 17M20 11.500h-9.500a6.500 6.500 0 0 0-6.500 6.500",
        cut: "M4 8V5.500A1.500 1.500 0 0 1 5.500 4H8M16 4h2.500A1.500 1.500 0 0 1 20 5.500V8M20 16v2.500a1.500 1.500 0 0 1-1.500 1.500H16M8 20H5.500A1.500 1.500 0 0 1 4 18.500V16M9 9h6v6H9z",
        card: "M3 5h18v14H3zM9 12a2 2 0 1 0 0-4a2 2 0 0 0 0 4zM5.500 16c.300-1.800 1.500-2.500 3.500-2.500s3.200.700 3.500 2.500M15 10h3M15 13.500h3",
        copy: "M9 9h11v11H9zM15 9V4H4v11h5",
        undo: "M8.500 4.500L4 9l4.500 4.500M4 9h10.500a5.500 5.500 0 0 1 0 11H9",
        trash: "M4 7h16M9 7V4h6v3M6.500 7l1 13h9l1-13M10 11v5.500M14 11v5.500",
        image: "M4 5h16v14H4zM4 16l4.500-4.500l4 4l2.500-2.500l5 5M9 9.500v.1",
        clip: "M19.500 11.500l-7.800 7.800a4.800 4.800 0 0 1-6.800-6.800l8-8a3.200 3.200 0 0 1 4.500 4.500l-7.900 7.900a1.600 1.600 0 0 1-2.300-2.300l7.200-7.200",
        microphone: "M12 3.500a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3zM5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3",
        clock: "M12 21a9 9 0 1 0 0-18a9 9 0 0 0 0 18zM12 7v5.500l3.500 2",
        sticker: "M5 4h14v9l-6 7H5zM19 13h-6v7M9 9v.1M14 9v.1M9 13c1.500 1.300 3 1.300 4 .5",
        face: "M12 21a9 9 0 1 0 0-18a9 9 0 0 0 0 18zM9 9.500v.1M15 9.500v.1M8 14c2 2.600 6 2.600 8 0",
        search: "M11 18a7 7 0 1 0 0-14a7 7 0 0 0 0 14zM16 16l4.500 4.500",
        sliders: "M4 8h9M17 8h3M4 16h3M11 16h9M15 10.200a2.200 2.200 0 1 0 0-4.400a2.200 2.200 0 0 0 0 4.400zM9 18.200a2.200 2.200 0 1 0 0-4.400a2.200 2.200 0 0 0 0 4.400z",
        palette: "M12 3a9 9 0 1 0 0 18c1.500 0 2-1 1.500-2.200c-.6-1.500.3-2.800 2-2.800H18a3 3 0 0 0 3-3c0-5.500-4-10-9-10zM8 11v.1M11 7.500v.1M15.500 8.500v.1",
        bell: "M6 16V11a6 6 0 0 1 12 0v5l1.500 2h-15zM10 20.500h4",
        bellOff: "M6 16V11a6 6 0 0 1 9.500-4.900M18 11v5l1.500 2H8M10 20.500h4M4 4l16 16",
        pin: "M9 4h6l-1 6l3 3v1.500H7V13l3-3zM12 14.500V20.500",
        tag: "M4 7h11l5 5l-5 5H4z",
        place: "M12 21c-4.500-5-7-8-7-11.500a7 7 0 0 1 14 0C19 13 16.500 16 12 21zM12 12a2.500 2.500 0 1 0 0-5a2.500 2.500 0 0 0 0 5z",
        globe: "M12 21a9 9 0 1 0 0-18a9 9 0 0 0 0 18zM3 12h18M12 3c-5 5.500-5 12.500 0 18M12 3c5 5.500 5 12.500 0 18",
        lock: "M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3",
        data: "M12 9c4.500 0 7.500-1.200 7.500-2.700S16.500 3.500 12 3.500S4.500 4.800 4.500 6.300S7.500 9 12 9zM4.500 6.300V17.500c0 1.600 3 3 7.500 3s7.500-1.400 7.500-3V6.300M4.500 12c0 1.600 3 2.800 7.500 2.800s7.500-1.200 7.500-2.800",
        info: "M12 21a9 9 0 1 0 0-18a9 9 0 0 0 0 18zM12 11v5.500M12 7.500v.1",
        more: "M12 5.500v.1M12 12v.1M12 18.500v.1"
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
            fillColor: ["send", "play", "tag"].includes(icon.name) ? icon.color : "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: icon.paths[icon.name] ?? "" }
        }
    }
}
