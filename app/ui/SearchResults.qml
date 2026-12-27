import QtQuick
import QtQuick.Controls.Basic

// People, groups and messages that go with what was typed.
Item {
    id: results

    required property ContactModel contacts
    required property ConversationModel conversations
    property alias words: search.words
    property alias within: search.within
    property string withinName
    signal chosen(string key)
    signal messageChosen(string key, var localId)
    signal everywhereChosen()

    SearchModel {
        id: search
        conversations: results.conversations
    }
    Rectangle {
        id: scope
        visible: search.within !== ""
        x: 14
        width: Math.min(parent.width - 28, scopeText.implicitWidth + 44)
        height: visible ? 28 : 0
        radius: 14
        color: Theme.selected

        Text {
            id: scopeText
            anchors { left: parent.left; leftMargin: 12; right: parent.right; rightMargin: 30; verticalCenter: parent.verticalCenter }
            text: Words.of("search.within", { name: results.withinName })
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.accent
            font.pixelSize: 13
        }
        AbstractButton {
            objectName: "searchEverywhere"
            anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
            width: 22
            height: 22
            text: Words.of("search.everywhere")
            onClicked: results.everywhereChosen()
            Icon {
                anchors.centerIn: parent
                name: "close"
                size: 12
                color: Theme.accent
            }
        }
    }
    ListView {
        id: list
        objectName: "hits"
        anchors { left: parent.left; right: parent.right; top: scope.bottom; topMargin: scope.visible ? 8 : 0; bottom: parent.bottom }
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}
        model: search.hits

        header: Column {
            width: list.width

            Repeater {
                // A few are enough: whoever is meant is found with one more letter.
                model: search.within === "" ? results.contacts : null

                Item {
                    id: person
                    required property string key
                    required property string name
                    required property string avatar
                    required property int index

                    objectName: "foundPerson"
                    visible: index < 5
                    width: list.width
                    height: visible ? 52 : 0

                    Rectangle {
                        anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
                        radius: 11
                        color: personHover.hovered ? Theme.hover : "transparent"
                    }
                    Avatar {
                        x: 18
                        anchors.verticalCenter: parent.verticalCenter
                        width: 36
                        height: 36
                        name: person.name
                        source: person.avatar
                    }
                    Text {
                        anchors { left: parent.left; leftMargin: 66; right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
                        text: person.name
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.text
                        font.pixelSize: 15
                    }
                    HoverHandler { id: personHover }
                    TapHandler { onTapped: results.chosen(person.key) }
                }
            }
            Text {
                x: 20
                height: visible ? 34 : 0
                visible: search.hits.length > 0
                verticalAlignment: Text.AlignVCenter
                text: Words.of("search.found", { count: search.hits.length + (search.hits.length >= 100 ? "+" : "") })
                color: Theme.dim
                font.pixelSize: 13
            }
        }
        delegate: Item {
            id: hit
            required property var modelData

            objectName: "hit"
            width: ListView.view.width
            height: 64

            Rectangle {
                anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
                radius: 11
                color: hover.hovered ? Theme.hover : "transparent"
            }
            Avatar {
                x: 18
                anchors.verticalCenter: parent.verticalCenter
                width: 40
                height: 40
                name: title.text
                source: hit.modelData.avatar
            }
            Text {
                id: title
                anchors { left: parent.left; leftMargin: 70; right: time.left; rightMargin: 8; bottom: parent.verticalCenter; bottomMargin: 2 }
                text: hit.modelData.title || Theme.unnamed
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font.pixelSize: 15
            }
            Text {
                id: time
                anchors { right: parent.right; rightMargin: 20; baseline: title.baseline }
                text: hit.modelData.time
                color: Theme.dim
                font.pixelSize: 12
            }
            Text {
                anchors { left: title.left; right: parent.right; rightMargin: 20; top: parent.verticalCenter; topMargin: 4 }
                text: hit.modelData.text
                textFormat: Text.StyledText
                elide: Text.ElideRight
                maximumLineCount: 1
                color: Theme.dim
                font.pixelSize: 13
            }
            HoverHandler { id: hover }
            TapHandler { onTapped: results.messageChosen(hit.modelData.key, hit.modelData.localId) }
        }
    }
    Text {
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20; topMargin: 70 }
        visible: search.hits.length === 0 && !search.searching && (search.within !== "" || results.contacts.rowCount() === 0)
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: Words.of("search.nothing")
        lineHeight: 1.2
        color: Theme.dim
        font.pixelSize: 14
    }
}
