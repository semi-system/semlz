import QtQuick
import QtQuick.Controls.Basic

// Who has seen a message in a group.
Popup {
    id: seen

    required property MessageModel messages
    // Their ids.
    required property var people
    signal personChosen(string id)
    // Read again when the members arrive.
    readonly property var shown: messages.members.length >= 0 ? messages.seenBy(people) : []

    objectName: "seenList"
    width: 260
    height: Math.min(contentHeight + 12, 300)
    padding: 6
    focus: true
    Component.onCompleted: messages.loadMembers()

    background: Rectangle {
        radius: 12
        color: Theme.card
        border { width: 1; color: Theme.line }
    }
    contentItem: ListView {
        implicitHeight: contentHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        model: seen.shown

        delegate: AbstractButton {
            id: person
            required property var modelData

            objectName: "seen " + modelData.id
            width: ListView.view.width
            height: 46
            text: modelData.name || Theme.unnamed
            onClicked: seen.personChosen(modelData.id)
            background: Rectangle {
                radius: 8
                color: person.hovered ? Theme.hover : "transparent"
                border { width: person.visualFocus ? 2 : 0; color: Theme.accent }
            }
            contentItem: Item {
                Avatar {
                    id: face
                    anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                    width: 32
                    height: 32
                    name: person.modelData.name
                    source: person.modelData.avatar
                }
                Text {
                    anchors { left: face.right; leftMargin: 10; right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    text: person.text
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.text
                    font.pixelSize: 14
                }
            }
        }
    }
}
