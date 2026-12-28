import QtQuick
import QtQuick.Controls.Basic

// People in a group whose names go with what is being written after an @.
Rectangle {
    id: list

    // As from MessageModel.members.
    property var members: []
    // What stands after the @.
    property string wanted
    readonly property var found: {
        const everyone = { id: "", name: Words.of("person.everyone"), avatar: "" };
        const words = Names.plain(wanted);
        return [everyone, ...members].filter(person => Names.plain(person.name).includes(words)).slice(0, 30);
    }
    property alias current: view.currentIndex
    signal chosen(var person)

    objectName: "mentions"
    width: 280
    height: Math.min(view.contentHeight, 240) + 12
    radius: 12
    color: Theme.card
    border { width: 1; color: Theme.line }

    ListView {
        id: view
        anchors { fill: parent; margins: 6 }
        clip: true
        model: list.found
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: SmoothBar {}

        delegate: Rectangle {
            id: row
            required property var modelData
            required property int index
            width: ListView.view.width
            height: 40
            radius: 8
            color: ListView.isCurrentItem || hover.hovered ? Theme.hover : "transparent"

            Avatar {
                x: 8
                anchors.verticalCenter: parent.verticalCenter
                width: 28
                height: 28
                name: row.modelData.name
                source: row.modelData.avatar
            }
            Text {
                anchors { left: parent.left; leftMargin: 46; right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                text: row.modelData.name
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font.pixelSize: 14
            }
            HoverHandler { id: hover }
            TapHandler { onTapped: list.chosen(row.modelData) }
        }
    }
}
