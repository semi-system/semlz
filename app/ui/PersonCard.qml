import QtQuick
import QtQuick.Controls.Basic

// Who someone is, and what can be done about it. Stays as long as People has somebody to show.
Popup {
    id: card

    required property People people
    readonly property var person: people.person
    readonly property bool known: person.id !== undefined
    // "ask" while words for a request are written, "rename" for a name of our own.
    property string mode
    signal writeChosen(string key)

    objectName: "personCard"
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: 380
    padding: 24
    modal: true
    focus: true
    onClosed: {
        mode = "";
        people.close();
    }

    Connections {
        target: card.people
        function onPersonChanged() {
            if (card.people.loading || card.known)
                card.open();
            else
                card.close();
        }
    }

    function finish() {
        people.act(person.id, mode === "ask" ? People.Ask : People.Rename, words.text);
        mode = "";
    }
    function begin(next) {
        mode = next;
        words.text = next === "ask" ? Words.of("person.greeting") : person.name === person.ownName ? "" : person.name;
        words.forceActiveFocus();
        words.selectAll();
    }

    Overlay.modal: Rectangle { color: Theme.dark ? "#8c000000" : "#59000000" }
    background: Rectangle {
        radius: 16
        color: Theme.card
        border { width: 1; color: Theme.line }
    }
    // Without it the keyboard would be nowhere once the field is gone, and Escape would close nothing.
    onModeChanged: if (!mode) content.forceActiveFocus()
    contentItem: Column {
        id: content
        spacing: 12

        Avatar {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 88
            height: 88
            name: card.person.name ?? ""
            source: card.person.avatar ?? ""
        }
        Text {
            objectName: "personName"
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: card.known ? card.person.name || Theme.unnamed : card.people.loading ? Words.of("app.loading") : Words.of("person.unknown")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 19; weight: Font.DemiBold }
        }
        component Line: Text {
            width: parent?.width ?? 0
            visible: text !== ""
            horizontalAlignment: Text.AlignHCenter
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 4
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
        Line { text: card.known && card.person.ownName !== card.person.name ? Words.of("person.ownName", { name: card.person.ownName }) : "" }
        Line { text: card.person.about ?? "" }
        Line { text: card.person.birthday ? Words.of("person.birthday", { day: card.person.birthday }) : "" }
        Rectangle {
            visible: (card.person.asking ?? false) && request.text !== ""
            width: parent.width
            height: request.implicitHeight + 20
            radius: 10
            color: Theme.field
            Text {
                id: request
                anchors { left: parent.left; right: parent.right; margins: 12; verticalCenter: parent.verticalCenter }
                text: card.person.words ?? ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Theme.text
                font.pixelSize: 14
            }
        }
        TextInputField {
            id: words
            objectName: "personWords"
            visible: card.mode !== ""
            width: parent.width
            maximumLength: card.mode === "ask" ? 150 : 40
            placeholderText: Words.of(card.mode === "ask" ? "person.words" : "person.newName")
            Accessible.name: placeholderText
            onAccepted: card.finish()
            Keys.onEscapePressed: card.mode = ""
        }
        Flow {
            id: main
            visible: card.known
            anchors.horizontalCenter: parent.horizontalCenter
            // In one line if they fit.
            width: {
                let whole = -spacing;
                for (const deed of children)
                    whole += deed.visible ? deed.implicitWidth + spacing : 0;
                return Math.min(parent.width, whole);
            }
            spacing: 8

            component Deed: ActionButton { enabled: !card.people.busy }
            Deed {
                objectName: "personDone"
                visible: card.mode !== ""
                kind: "main"
                text: Words.of(card.mode === "ask" ? "person.sendRequest" : "lock.save")
                onClicked: card.finish()
            }
            Deed {
                objectName: "personWrite"
                visible: card.mode === ""
                kind: card.person.isFriend ? "main" : ""
                text: Words.of("person.write")
                onClicked: {
                    const key = card.person.key;
                    card.close();
                    card.writeChosen(key);
                }
            }
            Deed {
                objectName: "personAccept"
                visible: card.mode === "" && (card.person.asking ?? false)
                kind: "main"
                text: Words.of("person.accept")
                onClicked: card.people.act(card.person.id, People.Accept)
            }
            Deed {
                objectName: "personReject"
                visible: card.mode === "" && (card.person.asking ?? false)
                text: Words.of("person.reject")
                onClicked: card.people.act(card.person.id, People.Reject)
            }
            Deed {
                objectName: "personAsk"
                visible: card.mode === "" && !card.person.isFriend && !card.person.isBlocked && !card.person.asked && !card.person.asking
                kind: "main"
                text: Words.of("person.ask")
                onClicked: card.begin("ask")
            }
            Deed {
                objectName: "personTakeBack"
                visible: card.mode === "" && (card.person.asked ?? false)
                text: Words.of("person.takeBack")
                onClicked: card.people.act(card.person.id, People.TakeBack)
            }
            Deed {
                objectName: "personRename"
                visible: card.mode === "" && (card.person.isFriend ?? false)
                text: Words.of("person.rename")
                onClicked: card.begin("rename")
            }
        }
        Row {
            visible: card.known && card.mode === ""
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 4

            SureButton {
                objectName: "personRemove"
                visible: card.person.isFriend ?? false
                enabled: !card.people.busy
                text: Words.of("person.remove")
                sureText: text
                onConfirmed: card.people.act(card.person.id, People.Remove)
            }
            ActionButton {
                objectName: "personBlock"
                kind: "link"
                enabled: !card.people.busy
                text: Words.of(card.person.isBlocked ? "person.unblock" : "person.block")
                onClicked: card.people.act(card.person.id, card.person.isBlocked ? People.Unblock : People.Block)
            }
        }
    }
}
