import QtQuick
import QtQuick.Controls.Basic

// Friends whose messages and calls are refused.
ListView {
    id: list

    required property People people
    signal personChosen(string id)

    clip: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: SmoothBar {}
    model: people.blocked
    Component.onCompleted: people.loadBlocked()

    delegate: Item {
        id: row
        required property var modelData

        width: ListView.view.width
        height: 56

        HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: list.personChosen(row.modelData.id) }
        Rectangle {
            anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
            radius: 11
            color: hover.hovered ? Theme.hover : "transparent"
        }
        Avatar {
            id: face
            anchors { left: parent.left; leftMargin: 18; verticalCenter: parent.verticalCenter }
            width: 38
            height: 38
            name: row.modelData.name
            source: row.modelData.avatar
        }
        Text {
            anchors { left: face.right; leftMargin: 12; right: unblock.left; rightMargin: 10; verticalCenter: parent.verticalCenter }
            text: row.modelData.name
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font.pixelSize: 15
        }
        ActionButton {
            id: unblock
            objectName: "unblock " + row.modelData.id
            anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
            implicitHeight: 32
            enabled: !list.people.busy
            text: Words.of("person.unblock")
            onClicked: list.people.act(row.modelData.id, People.Unblock)
        }
    }
    footer: Text {
        visible: list.count > 0
        height: visible ? implicitHeight + 24 : 0
        x: 20
        width: list.width - 40
        topPadding: 12
        text: Words.of("blocked.onlyFriends")
        wrapMode: Text.Wrap
        color: Theme.dim
        font.pixelSize: 13
    }
    Column {
        anchors.centerIn: parent
        visible: list.count === 0 && list.people.blockedKnown
        width: parent.width - 40
        spacing: 8

        Text {
            objectName: "nobodyBlocked"
            width: parent.width
            text: Words.of("blocked.none")
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: Theme.dim
            font.pixelSize: 14
        }
        Text {
            width: parent.width
            text: Words.of("blocked.onlyFriends")
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: Theme.dim
            font.pixelSize: 13
        }
    }
}
