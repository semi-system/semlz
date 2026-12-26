import QtQuick
import QtQuick.Controls.Basic

TextField {
    id: field

    property bool wrong

    implicitHeight: 46
    leftPadding: 14
    rightPadding: 14
    color: Theme.text
    placeholderTextColor: Theme.dim
    selectionColor: Theme.accent
    selectedTextColor: Theme.accentText
    font.pixelSize: 15
    background: Rectangle {
        radius: 10
        color: Theme.field
        border { width: field.activeFocus || field.wrong ? 1.5 : 0; color: field.wrong ? Theme.error : Theme.accent }
    }
}
