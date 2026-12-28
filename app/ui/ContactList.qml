import QtQuick
import QtQuick.Controls.Basic

// Friends, groups and requests, with a search that also finds others by their phone number.
Item {
    id: page

    required property ContactModel contacts
    required property People finder
    property string currentKey
    property string part: "friends"
    signal chosen(string key)
    signal personChosen(string id)
    signal newGroupChosen()

    Component.onCompleted: contacts.kind = ContactModel.Friends
    Component.onDestruction: contacts.kind = ContactModel.Everyone
    onPartChanged: contacts.kind = part === "groups" ? ContactModel.Groups : ContactModel.Friends

    TextInputField {
        id: search
        objectName: "contactSearch"
        anchors { left: parent.left; right: parent.right; leftMargin: 12; rightMargin: 12 }
        implicitHeight: 38
        placeholderText: Words.of("people.searchOrPhone")
        Accessible.name: placeholderText
        text: page.contacts.filter
        onTextEdited: page.contacts.filter = text
        // Never while it is being typed: the service counts such questions.
        onAccepted: if (page.finder.isPhone(text)) page.finder.find(text)
    }
    Row {
        id: parts
        anchors { top: search.bottom; topMargin: 6 }
        x: 20
        height: 34
        spacing: 16

        Repeater {
            model: [{ part: "friends", text: Words.of("people.title") }, { part: "groups", text: Words.of("people.groups") },
                    { part: "requests", text: Words.of("people.requests"), count: page.finder.received.length + page.finder.invitations.length },
                    { part: "blocked", text: Words.of("people.blocked") }]

            TabButton {
                id: tab
                required property var modelData
                readonly property bool here: page.part === modelData.part
                objectName: "people " + modelData.part
                width: implicitWidth
                height: 34
                padding: 0
                text: modelData.text
                onClicked: page.part = modelData.part
                background: Rectangle {
                    visible: tab.here || tab.visualFocus
                    y: tab.height - 4
                    height: 2
                    radius: 1
                    color: Theme.accent
                }
                contentItem: Row {
                    spacing: 5
                    Text {
                        height: 34
                        verticalAlignment: Text.AlignVCenter
                        text: tab.text
                        color: tab.here ? Theme.accent : tab.hovered ? Theme.text : Theme.dim
                        font { pixelSize: 13; weight: tab.here ? Font.DemiBold : Font.Normal }
                    }
                    Badge {
                        anchors.verticalCenter: parent.verticalCenter
                        count: tab.modelData.count ?? 0
                    }
                }
            }
        }
    }
    ActionButton {
        id: byPhone
        objectName: "findByPhone"
        anchors { top: parts.bottom; topMargin: visible ? 6 : 0; left: parent.left; right: parent.right; leftMargin: 12; rightMargin: 12 }
        visible: page.finder.isPhone(search.text)
        height: visible ? 40 : 0
        enabled: !page.finder.loading
        text: Words.of("people.findPhone", { phone: search.text.trim() })
        onClicked: page.finder.find(search.text)
    }
    ActionButton {
        id: newGroup
        objectName: "newGroup"
        anchors { top: byPhone.bottom; topMargin: visible ? 6 : 0; left: parent.left; right: parent.right; leftMargin: 12; rightMargin: 12 }
        visible: page.part === "groups"
        height: visible ? 40 : 0
        text: Words.of("group.new")
        onClicked: page.newGroupChosen()
    }
    Loader {
        anchors { left: parent.left; right: parent.right; top: byPhone.bottom; topMargin: 4; bottom: parent.bottom }
        active: page.part === "requests"
        sourceComponent: RequestList {
            people: page.finder
            onPersonChosen: id => page.personChosen(id)
        }
    }
    Loader {
        anchors { left: parent.left; right: parent.right; top: byPhone.bottom; topMargin: 4; bottom: parent.bottom }
        active: page.part === "blocked"
        sourceComponent: BlockedList {
            people: page.finder
            onPersonChosen: id => page.personChosen(id)
        }
    }
    ListView {
        id: list
        objectName: "contacts"
        visible: ["friends", "groups"].includes(page.part)
        anchors { left: parent.left; right: parent.right; top: newGroup.bottom; topMargin: 4; bottom: parent.bottom }
        model: page.contacts
        clip: true
        reuseItems: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: SmoothBar {}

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
                color: row.key === page.currentKey ? Theme.selected : hover.hovered ? Theme.hover : "transparent"
            }
            HoverHandler { id: hover }
            TapHandler { onTapped: page.chosen(row.key) }
            TapHandler {
                acceptedButtons: Qt.RightButton
                enabled: !row.group
                onTapped: page.personChosen(row.key.slice(2))
            }

            Avatar {
                id: face
                name: row.name
                source: row.avatar
                width: 38
                height: 38
                anchors { left: parent.left; leftMargin: 18; verticalCenter: parent.verticalCenter }
                TapHandler {
                    enabled: !row.group
                    onTapped: page.personChosen(row.key.slice(2))
                }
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
        visible: list.visible && list.count === 0
        width: parent.width - 40
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: Words.of(page.contacts.filter ? "people.notFound" : page.part === "groups" ? "people.noGroups" : "people.none")
        color: Theme.dim
        font.pixelSize: 14
    }
}
