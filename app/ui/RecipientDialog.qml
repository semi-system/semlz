import QtQuick
import QtQuick.Controls.Basic

// Asks who something is for, or whose card is to be sent.
Question {
    id: dialog

    property alias conversations: people.conversations
    property alias contacts: people.contacts
    property alias peopleOnly: people.peopleOnly
    property alias without: people.without
    property alias members: people.members
    property alias most: people.most
    property string confirm
    // Asks for a name too, if this says what for.
    property string nameHint
    // Chosen from the beginning.
    property var first: []
    signal decided(var keys, string name)

    function submit() {
        if (people.chosen.length === 0)
            return;
        if (nameHint !== "" && name.text.trim() === "") {
            name.forceActiveFocus();
            return;
        }
        decided(people.chosen, name.text.trim());
        close();
    }

    objectName: "recipients"
    Component.onCompleted: first.forEach(key => people.toggle(key))
    onOpened: (nameHint !== "" ? name : search).forceActiveFocus()

    RecipientModel {
        id: people
        conversations: null
        contacts: null
    }
    Column {
        width: parent.width
        spacing: 10

        TextInputField {
            id: name
            objectName: "recipientName"
            visible: dialog.nameHint !== ""
            width: parent.width
            maximumLength: 100
            placeholderText: dialog.nameHint
            Accessible.name: placeholderText
            onAccepted: search.forceActiveFocus()
        }
        TextInputField {
            id: search
            objectName: "recipientSearch"
            width: parent.width
            placeholderText: Words.of("people.search")
            Accessible.name: placeholderText
            onTextChanged: people.filter = text
            Keys.onDownPressed: list.incrementCurrentIndex()
            Keys.onUpPressed: list.decrementCurrentIndex()
            onTextEdited: list.currentIndex = 0
            // The first Enter chooses, the next one sends.
            onAccepted: {
                // Not from the list, which may still show whom the text before the last letter had found.
                const key = people.keyAt(list.currentIndex);
                if (key !== "" && !people.chosen.includes(key)) {
                    people.toggle(key);
                    selectAll();
                } else {
                    dialog.submit();
                }
            }
        }
        ListView {
            id: list
            objectName: "recipientList"
            width: parent.width
            height: Math.min(336, dialog.parent ? dialog.parent.height - 300 : 336)
            model: people
            clip: true
            reuseItems: true
            boundsBehavior: Flickable.StopAtBounds
            highlightMoveDuration: 0
            ScrollBar.vertical: SmoothBar {}

            delegate: AbstractButton {
                id: person
                required property int index
                required property string key
                required property string name
                required property string avatar
                required property bool ticked

                objectName: "recipient " + key
                width: ListView.view.width
                height: 48
                text: name
                Accessible.role: Accessible.CheckBox
                Accessible.checked: ticked
                focusPolicy: Qt.NoFocus
                onClicked: {
                    list.currentIndex = index;
                    people.toggle(key);
                }
                background: Rectangle {
                    radius: 10
                    color: person.hovered || person.ListView.isCurrentItem ? Theme.hover : "transparent"
                }
                Avatar {
                    x: 8
                    anchors.verticalCenter: parent.verticalCenter
                    width: 34
                    height: 34
                    name: person.name
                    source: person.avatar
                }
                contentItem: Text {
                    leftPadding: 54
                    rightPadding: 44
                    verticalAlignment: Text.AlignVCenter
                    text: person.name
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.text
                    font.pixelSize: 15
                }
                Rectangle {
                    anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
                    width: 20
                    height: 20
                    radius: 10
                    color: person.ticked ? Theme.accent : "transparent"
                    border { width: person.ticked ? 0 : 1.5; color: Theme.dim }

                    Icon {
                        anchors.centerIn: parent
                        visible: person.ticked
                        name: "tick"
                        size: 14
                        color: Theme.accentText
                    }
                }
            }
            Text {
                anchors.centerIn: parent
                visible: list.count === 0
                text: Words.of("people.notFound")
                color: Theme.dim
                font.pixelSize: 14
            }
        }
    }
    buttons: [
        ActionButton {
            text: Words.of("app.cancel")
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "sendToRecipients"
            kind: "main"
            text: dialog.confirm + (people.chosen.length > 1 ? " (" + people.chosen.length + ")" : "")
            enabled: people.chosen.length > 0 && (dialog.nameHint === "" || name.text.trim() !== "")
            onClicked: dialog.submit()
        }
    ]
}
