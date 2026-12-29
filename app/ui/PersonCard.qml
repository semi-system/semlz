import QtQuick
import QtQuick.Controls.Basic

// Who someone is, and what can be done about it. Stays as long as People has somebody to show.
Popup {
    id: card

    required property People people
    // For the names of groups.
    required property ContactModel contacts
    readonly property var person: people.person
    readonly property bool known: person.id !== undefined
    // "ask" while words for a request are written, "rename" for a name of our own.
    property string mode
    property bool showsGroups
    // Without a name and a picture if it is a group.
    signal writeChosen(string key, string name, string face)
    signal shareChosen(string id)
    // The second one is shown if the first cannot be had.
    signal pictureChosen(string source, string otherwise)

    objectName: "personCard"
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: 380
    height: Math.min(contentHeight, parent ? parent.height - 40 : contentHeight)
    padding: 0
    modal: true
    focus: true
    onClosed: {
        mode = "";
        showsGroups = false;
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
    contentItem: Flickable {
        id: content
        implicitHeight: all.height
        contentHeight: all.height
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: SmoothBar {}

        Column {
            id: all
            width: parent.width
            spacing: 12
            bottomPadding: 12

            component Fact: Row {
                property string name
                property string value
                visible: value !== ""
                x: 20
                spacing: 12
                Text {
                    width: 92
                    text: parent.name
                    color: Theme.dim
                    font.pixelSize: 14
                }
                Text {
                    width: 230
                    text: parent.value
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: Theme.text
                    font.pixelSize: 14
                }
            }
            component Line: Rectangle {
                width: parent?.width ?? 0
                height: 1
                color: Theme.line
            }
            component Entry: AbstractButton {
                id: entry
                property string drawing
                property bool danger
                width: parent?.width ?? 0
                height: visible ? 40 : 0
                enabled: !card.people.busy
                background: Rectangle {
                    anchors { fill: parent; leftMargin: 10; rightMargin: 10 }
                    radius: 9
                    color: entry.hovered || entry.visualFocus ? Theme.hover : "transparent"
                }
                contentItem: Item {
                    Icon {
                        x: 20
                        anchors.verticalCenter: parent.verticalCenter
                        name: entry.drawing
                        size: 19
                        color: entry.danger ? Theme.error : Theme.dim
                    }
                    Text {
                        x: 52
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.text
                        color: entry.danger ? Theme.error : Theme.text
                        font.pixelSize: 14
                    }
                }
            }

            Item {
                width: parent.width
                height: 190
                // The corners of the card stay round.
                Rectangle {
                    width: parent.width
                    height: 130
                    topLeftRadius: 16
                    topRightRadius: 16
                    color: Theme.field
                }
                Image {
                    objectName: "personCover"
                    readonly property real sharp: Screen.devicePixelRatio
                    width: parent.width
                    height: 130
                    source: card.person.cover ? card.person.cover + "?fill&radius=" + Math.round(16 * sharp) : ""
                    sourceSize: Qt.size(Math.round(width * sharp), Math.round(height * sharp))
                    HoverHandler { enabled: !!card.person.cover; cursorShape: Qt.PointingHandCursor }
                }
                Rectangle {
                    id: round
                    x: 16
                    y: 86
                    width: 92
                    height: 92
                    radius: 46
                    color: Theme.card
                    Avatar {
                        objectName: "personPicture"
                        anchors.centerIn: parent
                        width: 84
                        height: 84
                        name: card.person.name ?? ""
                        source: card.person.avatar ?? ""
                        HoverHandler { enabled: !!card.person.largeAvatar; cursorShape: Qt.PointingHandCursor }
                    }
                }
                // For both pictures. The one of the person lies over the cover, and is meant wherever its circle is.
                Item {
                    anchors.fill: parent
                    TapHandler {
                        // Only for itself. Otherwise what lies under the card is clicked as well.
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: point => {
                            const inCircle = Math.hypot(point.position.x - round.x - 46, point.position.y - round.y - 46) <= 46;
                            if (inCircle && card.person.largeAvatar)
                                card.pictureChosen(card.person.largeAvatar, card.person.avatar);
                            else if (!inCircle && point.position.y < 130 && card.person.cover)
                                card.pictureChosen(card.person.cover, "");
                        }
                    }
                }
                Row {
                    x: 122
                    y: 138
                    Text {
                        objectName: "personName"
                        width: Math.min(implicitWidth, 200)
                        height: 34
                        verticalAlignment: Text.AlignVCenter
                        text: card.known ? card.person.name || Theme.unnamed : card.people.loading ? Words.of("app.loading") : Words.of("person.unknown")
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.text
                        font { pixelSize: 18; weight: Font.DemiBold }
                    }
                    IconButton {
                        objectName: "personRename"
                        visible: card.mode === "" && (card.person.isFriend ?? false)
                        enabled: !card.people.busy
                        drawing: "pencil"
                        drawingSize: 16
                        text: Words.of("person.rename")
                        onClicked: card.begin("rename")
                    }
                }
                OverlayButton {
                    objectName: "closePerson"
                    anchors { right: parent.right; top: parent.top; margins: 10 }
                    drawing: "close"
                    text: Words.of("app.close")
                    onClicked: card.close()
                }
            }
            Rectangle {
                visible: (card.person.asking ?? false) && request.text !== ""
                x: 20
                width: parent.width - 40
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
                x: 20
                width: parent.width - 40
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
                    return Math.min(parent.width - 40, whole);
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
                        const person = card.person;
                        card.close();
                        card.writeChosen(person.key, person.name, person.avatar);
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
                    visible: card.mode === "" && !card.person.isOfficial && !card.person.isFriend && !card.person.isBlocked && !card.person.asked && !card.person.asking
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
            }
            Line { visible: card.known }
            Column {
                visible: card.known
                width: parent.width
                spacing: 9
                Text {
                    x: 20
                    visible: facts.some(fact => fact.value !== "")
                    readonly property var facts: parent.children.filter(child => child.value !== undefined)
                    text: Words.of("person.about")
                    color: Theme.text
                    font { pixelSize: 15; weight: Font.DemiBold }
                }
                Fact { name: Words.of("person.ownName"); value: card.known && card.person.ownName !== card.person.name ? card.person.ownName : "" }
                Fact { name: Words.of("person.status"); value: card.person.about ?? "" }
                Fact { name: Words.of("person.gender"); value: card.person.gender ?? "" }
                Fact { name: Words.of("person.birthday"); value: card.person.birthday ?? "" }
                Fact { name: Words.of("person.phone"); value: card.person.phone ?? "" }
            }
            Line { visible: card.known }
            Column {
                visible: card.known
                width: parent.width

                Entry {
                    objectName: "commonGroups"
                    visible: (card.person.groups?.length ?? 0) > 0
                    drawing: "people"
                    text: Words.of("person.groups", { count: card.person.groups?.length ?? 0 })
                    onClicked: card.showsGroups = !card.showsGroups
                }
                Repeater {
                    model: card.showsGroups ? card.person.groups : []
                    AbstractButton {
                        id: place
                        required property string modelData
                        objectName: "common " + modelData
                        width: parent.width
                        height: 44
                        text: card.contacts.nameOf(modelData) || Theme.unnamed
                        onClicked: {
                            const key = modelData;
                            card.close();
                            card.writeChosen(key, "", "");
                        }
                        background: Rectangle {
                            anchors { fill: parent; leftMargin: 40; rightMargin: 10 }
                            radius: 9
                            color: place.hovered || place.visualFocus ? Theme.hover : "transparent"
                        }
                        contentItem: Item {
                            Avatar {
                                x: 52
                                anchors.verticalCenter: parent.verticalCenter
                                width: 30
                                height: 30
                                name: place.text
                                source: card.contacts.avatarOf(place.modelData)
                            }
                            Text {
                                anchors { left: parent.left; leftMargin: 92; right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
                                text: place.text
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: Theme.text
                                font.pixelSize: 14
                            }
                        }
                    }
                }
                Entry {
                    objectName: "personShare"
                    visible: !card.person.isOfficial
                    drawing: "card"
                    text: Words.of("person.share")
                    onClicked: card.shareChosen(card.person.id)
                }
                Entry {
                    objectName: "personBlock"
                    drawing: "lock"
                    text: Words.of(card.person.isBlocked ? "person.unblock" : "person.block")
                    onClicked: card.people.act(card.person.id, card.person.isBlocked ? People.Unblock : People.Block)
                }
                Entry {
                    objectName: "personRemove"
                    visible: card.person.isFriend ?? false
                    danger: true
                    drawing: "trash"
                    // What cannot be taken back takes a second press.
                    property bool asking
                    text: Words.of(asking ? "person.removeSure" : "person.remove")
                    onActiveFocusChanged: if (!activeFocus) asking = false
                    onClicked: {
                        if (asking)
                            card.people.act(card.person.id, People.Remove);
                        asking = !asking;
                        forceActiveFocus();
                    }
                }
            }
        }
    }
}
