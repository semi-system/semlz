import QtQuick
import QtQuick.Controls.Basic

Button {
    id: button

    // "main", "danger", "link" or plain.
    property string kind
    readonly property color ink: kind === "main" ? Theme.accentText : kind === "danger" ? "#ffffff" : kind === "link" ? Theme.accent : Theme.text

    implicitHeight: 40
    leftPadding: kind === "link" ? 8 : 18
    rightPadding: leftPadding
    opacity: enabled ? 1 : 0.5
    font { pixelSize: 14; weight: kind ? Font.DemiBold : Font.Normal }

    contentItem: Text {
        text: button.text
        textFormat: Text.PlainText
        font: button.font
        color: button.ink
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }
    background: Rectangle {
        radius: 9
        color: button.kind === "main" ? Theme.accent : button.kind === "danger" ? Theme.alert : button.kind === "link" ? "transparent" : Theme.field
        border { width: button.visualFocus ? 2 : 0; color: button.kind === "main" ? Theme.text : Theme.accent }
        opacity: button.down ? 0.75 : button.hovered ? 0.9 : 1
    }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
}
