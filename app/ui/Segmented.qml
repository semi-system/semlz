import QtQuick
import QtQuick.Controls.Basic

// A few choices side by side, one of them taken.
Rectangle {
    id: segmented

    // As { value, text }.
    property var options: []
    property var value
    signal chosen(var value)

    implicitWidth: row.width + 6
    implicitHeight: 36
    radius: 9
    color: Theme.field

    Row {
        id: row
        anchors.centerIn: parent

        Repeater {
            model: segmented.options

            AbstractButton {
                id: option
                required property var modelData
                readonly property bool taken: segmented.value === modelData.value

                objectName: "option " + modelData.value
                height: 30
                leftPadding: 12
                rightPadding: 12
                text: modelData.text
                onClicked: segmented.chosen(modelData.value)
                background: Rectangle {
                    radius: 7
                    color: option.taken ? Theme.accent : option.hovered ? Theme.hover : "transparent"
                    border { width: option.visualFocus ? 2 : 0; color: Theme.text }
                }
                contentItem: Text {
                    text: option.text
                    verticalAlignment: Text.AlignVCenter
                    color: option.taken ? Theme.accentText : Theme.text
                    font.pixelSize: 13
                }
            }
        }
    }
}
