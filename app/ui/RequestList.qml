import QtQuick
import QtQuick.Controls.Basic

// Who wants us in a group, who wants to become a friend, whom we have asked, and whom we may know.
ListView {
    id: list

    required property People people
    signal personChosen(string id)

    clip: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: SmoothBar {}
    function entries(part, people) {
        return people.map(person => ({ person: person, part: part }));
    }
    model: entries("received", people.received).concat(entries("sent", people.sent), entries("suggested", people.suggested))

    // There is no news of these by itself.
    Component.onCompleted: people.loadInvitations()
    header: Column {
        width: ListView.view.width

        Text {
            visible: list.people.invitations.length > 0
            x: 20
            height: 32
            verticalAlignment: Text.AlignVCenter
            text: Words.of("invitations.title")
            color: Theme.dim
            font { pixelSize: 13; weight: Font.DemiBold }
        }
        Repeater {
            model: list.people.invitations

            Item {
                id: invitation
                required property var modelData
                width: parent.width
                height: modelData.waits ? 60 : 104

                Avatar {
                    x: 18
                    y: 10
                    width: 40
                    height: 40
                    name: invitation.modelData.name
                    source: invitation.modelData.avatar
                }
                Text {
                    objectName: "invitation " + invitation.modelData.id
                    x: 70
                    y: 10
                    width: parent.width - x - 20
                    text: invitation.modelData.name || Theme.unnamed
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.text
                    font { pixelSize: 15; weight: Font.DemiBold }
                }
                Text {
                    x: 70
                    y: 31
                    width: parent.width - x - 20
                    text: invitation.modelData.waits ? Words.of("invitations.waits") : Words.of("invitations.by", { name: invitation.modelData.by || Theme.unnamed })
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.dim
                    font.pixelSize: 13
                }
                Row {
                    visible: !invitation.modelData.waits
                    x: 70
                    y: 58
                    spacing: 8
                    ActionButton {
                        objectName: "joinGroup " + invitation.modelData.id
                        implicitHeight: 34
                        kind: "main"
                        enabled: !list.people.busy
                        text: Words.of("invitations.join")
                        onClicked: list.people.answerInvitation(invitation.modelData.id, true)
                    }
                    ActionButton {
                        objectName: "declineGroup " + invitation.modelData.id
                        implicitHeight: 34
                        enabled: !list.people.busy
                        text: Words.of("person.reject")
                        onClicked: list.people.answerInvitation(invitation.modelData.id, false)
                    }
                }
            }
        }
    }

    delegate: Item {
        id: row
        required property var modelData
        required property int index
        readonly property var person: modelData.person
        readonly property bool received: modelData.part === "received"
        readonly property bool suggested: modelData.part === "suggested"
        readonly property bool first: index === 0 || list.model[index - 1].part !== modelData.part

        width: ListView.view.width
        height: (first ? 32 : 0) + (received ? 104 : 60)

        Text {
            visible: row.first
            x: 20
            height: 32
            verticalAlignment: Text.AlignVCenter
            text: Words.of(row.received ? "requests.received" : row.suggested ? "requests.suggested" : "requests.sent")
            color: Theme.dim
            font { pixelSize: 13; weight: Font.DemiBold }
        }
        Item {
            id: about
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: row.received ? 104 : 60

            HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: list.personChosen(row.person.id) }
            Avatar {
                x: 18
                y: 10
                width: 40
                height: 40
                name: row.person.name
                source: row.person.avatar
            }
            Text {
                x: 70
                y: 10
                width: parent.width - x - (row.received ? 20 : takeBack.width + 24)
                text: row.person.name || Theme.unnamed
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font { pixelSize: 15; weight: Font.DemiBold }
            }
            Text {
                x: 70
                y: 31
                width: parent.width - x - 20
                text: row.person.words || Words.of(row.received ? "requests.noWords" : row.suggested ? "requests.mayKnow" : "requests.waiting")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                maximumLineCount: 1
                color: Theme.dim
                font.pixelSize: 13
            }
            Row {
                visible: row.received
                x: 70
                y: 58
                spacing: 8
                ActionButton {
                    objectName: "accept " + row.person.id
                    implicitHeight: 34
                    kind: "main"
                    enabled: !list.people.busy
                    text: Words.of("person.accept")
                    onClicked: list.people.act(row.person.id, People.Accept)
                }
                ActionButton {
                    objectName: "reject " + row.person.id
                    implicitHeight: 34
                    enabled: !list.people.busy
                    text: Words.of("person.reject")
                    onClicked: list.people.act(row.person.id, People.Reject)
                }
            }
            ActionButton {
                id: takeBack
                objectName: (row.suggested ? "dismiss " : "takeBack ") + row.person.id
                visible: !row.received
                anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                implicitHeight: 32
                enabled: !list.people.busy
                text: Words.of(row.suggested ? "person.dismiss" : "person.takeBack")
                onClicked: row.suggested ? list.people.act(row.person.id, People.Dismiss, row.person.suggestion) : list.people.act(row.person.id, People.TakeBack)
            }
        }
    }
    Text {
        anchors.centerIn: parent
        visible: list.count === 0 && list.people.invitations.length === 0
        text: Words.of("requests.none")
        color: Theme.dim
        font.pixelSize: 14
    }
}
