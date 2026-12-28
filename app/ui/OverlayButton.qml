import QtQuick
import QtQuick.Controls.Basic

// On top of a picture or a film.
AbstractButton {
    id: round

    property string drawing
    // Written on it instead of a drawing, for what has none that everybody knows.
    property string letters
    // It is on.
    property bool lit: false

    width: letters ? 62 : 44
    height: 44
    background: Rectangle {
        radius: 22
        color: round.lit ? Theme.accent : round.hovered || round.visualFocus ? "#4dffffff" : "#26ffffff"
    }
    Text {
        anchors.centerIn: parent
        text: round.letters
        color: round.lit ? Theme.accentText : "#ffffff"
        font { pixelSize: 14; weight: Font.DemiBold }
    }
    Icon {
        anchors.centerIn: parent
        visible: round.letters === ""
        name: round.drawing
        color: "#ffffff"
    }
    ToolTip.visible: hovered && enabled
    ToolTip.delay: 600
    ToolTip.text: text
    HoverHandler { enabled: round.enabled; cursorShape: Qt.PointingHandCursor }
}
