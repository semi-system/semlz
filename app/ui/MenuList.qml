import QtQuick
import QtQuick.Controls.Basic

// Things to choose from, on a card. `{name, icon, text, run, [danger], [ink], [ticked], [stays]}`: `ink` colours
// the drawing, and `stays` keeps the menu open.
Rectangle {
    id: list

    property var actions: []
    signal finished()
    // As wide as the longest text needs, within reason.
    property real longest

    implicitWidth: Math.max(236, Math.min(320, Math.ceil(longest) + 12))
    implicitHeight: entries.height + 12
    radius: 12
    color: Theme.card
    border { width: 1; color: Theme.line }

    Column {
        id: entries
        x: 6
        y: 6
        width: parent.width - 12

        Repeater {
            model: list.actions

            AbstractButton {
                id: entry
                required property var modelData
                readonly property color ink: modelData.danger ? Theme.error : Theme.text

                objectName: "menu " + modelData.name
                width: entries.width
                height: 36
                text: modelData.text
                onClicked: {
                    // Doing it may replace this entry, and closing takes the whole menu away.
                    const menu = list;
                    const stays = modelData.stays ?? false;
                    modelData.run();
                    if (!stays)
                        menu.finished();
                }
                background: Rectangle {
                    radius: 8
                    color: entry.hovered || entry.visualFocus ? Theme.hover : "transparent"
                }
                Icon {
                    x: 10
                    anchors.verticalCenter: parent.verticalCenter
                    name: entry.modelData.icon
                    size: 18
                    color: entry.modelData.ink || (entry.modelData.danger ? entry.ink : Theme.dim)
                }
                Icon {
                    visible: entry.modelData.ticked ?? false
                    anchors { right: parent.right; rightMargin: 10; verticalCenter: parent.verticalCenter }
                    name: "tick"
                    size: 16
                    color: Theme.accent
                }
                contentItem: Text {
                    onImplicitWidthChanged: list.longest = Math.max(list.longest, implicitWidth)
                    leftPadding: 40
                    rightPadding: entry.modelData.ticked === undefined ? 12 : 30
                    verticalAlignment: Text.AlignVCenter
                    text: entry.text
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: entry.ink
                    font.pixelSize: 14
                }
            }
        }
    }
}
