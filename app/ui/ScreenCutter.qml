import QtQuick

// Covers all displays with a picture of themselves, so that a part of it can be chosen.
Item {
    id: cutter

    signal picked(url file)
    signal refused()

    readonly property ScreenGrab grab: ScreenGrab { onRefused: cutter.refused() }

    function start() {
        grab.take();
    }
    function finish(shot, part, marks) {
        const file = grab.cut(shot, part, marks);
        if (file.toString() !== "")
            picked(file);
    }

    Instantiator {
        model: cutter.grab.shots

        Window {
            id: cover
            required property var modelData
            required property int index

            // Windows cannot choose their place there, but may fill a display.
            readonly property bool fills: Qt.platform.pluginName.startsWith("wayland")

            objectName: "cover"
            screen: Application.screens[modelData.screen]
            x: screen.virtualX
            y: screen.virtualY
            width: screen.width
            height: screen.height
            flags: Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool
            color: "black"
            Component.onCompleted: {
                if (fills)
                    showFullScreen();
                else
                    show();
                if (Qt.platform.pluginName !== "offscreen")
                    raise();
                requestActivate();
            }

            CutView {
                anchors.fill: parent
                focus: true
                source: cover.modelData.source
                grab: cutter.grab
                shot: cover.index
                onCancelled: cutter.grab.forget()
                onChosen: (part, marks) => cutter.finish(cover.index, part, marks)
            }
        }
    }
}
