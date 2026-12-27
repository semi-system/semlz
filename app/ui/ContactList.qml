import QtQuick
import QtQuick.Controls.Basic

Item {
    id: people

    required property ContactModel contacts
    property string currentKey
    signal chosen(string key)

    TextInputField {
        id: search
        objectName: "contactSearch"
        anchors { left: parent.left; right: parent.right; leftMargin: 12; rightMargin: 12 }
        implicitHeight: 38
        placeholderText: Words.of("people.search")
        Accessible.name: placeholderText
        text: people.contacts.filter
        onTextEdited: people.contacts.filter = text
    }
    ListView {
        id: list
        objectName: "contacts"
        anchors { left: parent.left; right: parent.right; top: search.bottom; topMargin: 8; bottom: parent.bottom }
        model: people.contacts
        clip: true
        reuseItems: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}

        delegate: Item {
            id: row

            required property string key
            required property string name
            required property bool group
            required property string avatar

            width: ListView.view.width
            height: 56

            Rectangle {
                anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
                radius: 11
                color: row.key === people.currentKey ? Theme.selected : hover.hovered ? Theme.hover : "transparent"
            }
            HoverHandler { id: hover }
            TapHandler { onTapped: people.chosen(row.key) }

            Avatar {
                id: face
                name: row.name
                source: row.avatar
                width: 38
                height: 38
                anchors { left: parent.left; leftMargin: 18; verticalCenter: parent.verticalCenter }
            }
            Text {
                anchors { left: face.right; leftMargin: 12; right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
                text: row.name
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font.pixelSize: 15
            }
        }
    }
    Text {
        anchors.centerIn: list
        visible: list.count === 0
        width: parent.width - 40
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: people.contacts.filter ? Words.of("people.notFound") : Words.of("people.none")
        color: Theme.dim
        font.pixelSize: 14
    }
}
