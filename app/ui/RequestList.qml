import QtQuick
import QtQuick.Controls.Basic

// Who wants to become a friend, and whom we have asked.
ListView {
    id: list

    required property People people
    signal personChosen(string id)

    clip: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}
    model: people.received.map(person => ({ person: person, received: true })).concat(people.sent.map(person => ({ person: person, received: false })))

    delegate: Item {
        id: row
        required property var modelData
        required property int index
        readonly property var person: modelData.person
        readonly property bool first: index === 0 || list.model[index - 1].received !== modelData.received

        width: ListView.view.width
        height: (first ? 32 : 0) + (modelData.received ? 104 : 60)

        Text {
            visible: row.first
            x: 20
            height: 32
            verticalAlignment: Text.AlignVCenter
            text: Words.of(row.modelData.received ? "requests.received" : "requests.sent")
            color: Theme.dim
            font { pixelSize: 13; weight: Font.DemiBold }
        }
        Item {
            id: about
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: row.modelData.received ? 104 : 60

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
                width: parent.width - x - (row.modelData.received ? 20 : takeBack.width + 24)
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
                text: row.person.words || (row.modelData.received ? Words.of("requests.noWords") : Words.of("requests.waiting"))
                textFormat: Text.PlainText
                elide: Text.ElideRight
                maximumLineCount: 1
                color: Theme.dim
                font.pixelSize: 13
            }
            Row {
                visible: row.modelData.received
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
                objectName: "takeBack " + row.person.id
                visible: !row.modelData.received
                anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                implicitHeight: 32
                enabled: !list.people.busy
                text: Words.of("person.takeBack")
                onClicked: list.people.act(row.person.id, People.TakeBack)
            }
        }
    }
    Text {
        anchors.centerIn: parent
        visible: list.count === 0
        text: Words.of("requests.none")
        color: Theme.dim
        font.pixelSize: 14
    }
}
