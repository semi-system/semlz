import QtQuick

// Covers all displays with a picture of themselves, so that a part of it can be chosen.
Item {
    id: cutter

    signal picked(url file)
    signal refused()

    readonly property ScreenGrab grab: ScreenGrab {}

    function start() {
        if (!grab.take())
            refused();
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

            objectName: "cover"
            screen: modelData.screen
            x: screen.virtualX
            y: screen.virtualY
            width: screen.width
            height: screen.height
            flags: Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool
            color: "black"
            visible: true
            Component.onCompleted: {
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
