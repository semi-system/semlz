import QtQuick

// Moves a view with the wheel of a mouse. Flickable stops after every notch before it moves on, and goes a short way
// only; here the notches add up to one movement that slows down at its end.
Item {
    id: glide

    required property Flickable view
    // What is still to go. Not where to go, for rows that are created on the way move everything.
    property real remaining: 0
    readonly property bool running: frames.running

    function stop() {
        remaining = 0;
        frames.stop();
    }
    function room(down) {
        const top = view.originY - view.topMargin;
        const bottom = view.originY + view.contentHeight + view.bottomMargin - view.height;
        return down ? Math.max(0, bottom - view.contentY) : Math.min(0, top - view.contentY);
    }

    WheelHandler {
        parent: glide.view
        acceptedModifiers: Qt.NoModifier
        onWheel: event => {
            const way = -event.angleDelta.y / 120 * Application.styleHints.wheelScrollLines * 36;
            if (way === 0 || Math.abs(glide.room(way > 0)) < 1) {
                event.accepted = false; // For what is around it.
                return;
            }
            // Turning back counts at once.
            glide.remaining = (glide.remaining * way > 0 ? glide.remaining : 0) + way;
            frames.start();
        }
    }
    FrameAnimation {
        id: frames
        onTriggered: {
            if (glide.view.dragging) {
                glide.stop();
                return;
            }
            const step = glide.remaining * (1 - Math.exp(-Math.min(frameTime, 0.05) / 0.07));
            const room = glide.room(step > 0);
            const going = Math.abs(step) < Math.abs(room) ? step : room;
            glide.view.contentY += going;
            glide.remaining -= step;
            if (going !== step || Math.abs(glide.remaining) < 0.5)
                glide.stop();
        }
    }
}
