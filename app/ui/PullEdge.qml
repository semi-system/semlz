import QtQuick

// The edge of a list or a panel. Pulling it changes the width, and pressing twice gives it the usual one again.
MouseArea {
    id: edge

    required property Item side
    // Whether it lies on the left of what it changes.
    property bool before
    property real least
    property real most
    signal pulled(real width)
    // Once it is let go.
    signal chosen(real width)
    signal usualChosen()

    property real from
    property real begin
    property real wanted

    width: 9
    z: 5
    hoverEnabled: true
    preventStealing: true
    cursorShape: Qt.SplitHCursor
    onPressed: mouse => {
        begin = mapToItem(null, mouse.x, 0).x;
        from = side.width;
        wanted = from;
    }
    onPositionChanged: mouse => {
        if (!pressed)
            return;
        const way = mapToItem(null, mouse.x, 0).x - begin;
        wanted = Math.round(Math.max(least, Math.min(most, from + (before ? -way : way))));
        pulled(wanted);
    }
    onReleased: wanted !== from ? chosen(wanted) : pulled(0)
    onDoubleClicked: usualChosen()

    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        width: 2
        height: parent.height
        visible: edge.containsMouse || edge.pressed
        color: Theme.accent
        opacity: edge.pressed ? 1 : 0.5
    }
}
