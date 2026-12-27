import QtQuick

// Plays a sticker whose frames lie side by side in one picture. Draws only when the frame changes, and
// stops after a while, so that a conversation full of them costs nothing.
Item {
    id: sticker

    property alias source: strip.source
    // Whether it moves now. Every time this becomes true it starts again.
    property bool playing: true
    property int rounds: 5

    readonly property bool ready: strip.status === Image.Ready && strip.implicitHeight > 0
    // They are squares.
    readonly property int frames: ready ? Math.max(1, Math.round(strip.implicitWidth / strip.implicitHeight)) : 1
    property int frame: 0
    property int round: 0

    clip: true
    onPlayingChanged: round = 0

    Image {
        id: strip
        x: -sticker.frame * sticker.width
        width: sticker.width * sticker.frames
        height: sticker.height
        sourceSize.height: Math.round(sticker.height * Screen.devicePixelRatio)
    }
    Timer {
        running: sticker.playing && sticker.frames > 1 && sticker.round < sticker.rounds && sticker.visible
        repeat: true
        // A round takes about a second, as with those of the service.
        interval: Math.max(30, Math.min(300, 1000 / sticker.frames))
        onTriggered: {
            sticker.frame = (sticker.frame + 1) % sticker.frames;
            if (sticker.frame === 0)
                ++sticker.round;
        }
    }
}
