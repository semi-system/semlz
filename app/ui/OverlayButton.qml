import QtQuick
import QtQuick.Controls.Basic

// On top of a picture or a film.
AbstractButton {
    id: round

    property string drawing

    width: 44
    height: 44
    background: Rectangle {
        radius: 22
        color: round.hovered || round.visualFocus ? "#4dffffff" : "#26ffffff"
    }
    Icon {
        anchors.centerIn: parent
        name: round.drawing
        color: "#ffffff"
    }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
}
