import QtQuick

// On the picture of somebody who is here now.
Rectangle {
    // What the picture lies on.
    property color ground

    anchors { right: parent.right; bottom: parent.bottom }
    width: 13
    height: 13
    radius: 6.5
    color: "#3fb950"
    border { width: 2; color: ground }
}
