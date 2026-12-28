import QtQuick
import QtQuick.Controls.Basic

// A group at a glance. What can be done about it is in the panel beside the messages.
Popup {
    id: card

    required property Groups groups
    required property MessageModel messages
    required property string title
    required property string face
    readonly property var group: groups.group
    signal pictureChosen(string source)
    signal personChosen(string id)
    // Something of the conversation.
    signal sharedChosen(SharedModel shared, var item)
    // A page of the panel.
    signal pageChosen(string page)
    signal renameChosen()
    signal leaveChosen()

    objectName: "groupCard"
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: 380
    height: Math.min(contentHeight, parent ? parent.height - 40 : contentHeight)
    padding: 0
    modal: true
    focus: true

    // Leads to somewhere else, so the card is not needed any more. Only once it is gone, or it would take the keyboard away
    // from there.
    property var next: null
    function leaveTo(way) {
        next = way;
        close();
    }
    onClosed: if (next) next()

    Overlay.modal: Rectangle { color: Theme.dark ? "#8c000000" : "#59000000" }
    background: Rectangle {
        radius: 16
        color: Theme.card
        border { width: 1; color: Theme.line }
    }

    component Line: Rectangle {
        width: parent?.width ?? 0
        height: 1
        color: Theme.line
    }
    component Heading: Text {
        x: 20
        color: Theme.text
        font { pixelSize: 14; weight: Font.DemiBold }
    }
    component Entry: AbstractButton {
        id: entry
        property string drawing
        property bool danger
        width: parent?.width ?? 0
        height: visible ? 40 : 0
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
    SharedModel {
        id: pictures
        messages: card.messages
        key: card.messages.conversationKey
        most: 4
    }

    contentItem: Flickable {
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

            Item {
                width: parent.width
                height: 52
                Text {
                    x: 20
                    anchors.verticalCenter: parent.verticalCenter
                    text: Words.of("group.title")
                    color: Theme.text
                    font { pixelSize: 16; weight: Font.DemiBold }
                }
                IconButton {
                    objectName: "closeGroupCard"
                    anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                    drawing: "close"
                    text: Words.of("app.close")
                    onClicked: card.close()
                }
                Line { anchors.bottom: parent.bottom }
            }
            Item {
                width: parent.width
                height: 72
                Avatar {
                    objectName: "groupFace"
                    x: 20
                    width: 72
                    height: 72
                    name: card.title
                    source: card.face
                    HoverHandler { enabled: card.face !== ""; cursorShape: Qt.PointingHandCursor }
                    // Here and below, only for itself. Otherwise what lies under the popup is clicked as well.
                    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; enabled: card.face !== ""; onTapped: card.pictureChosen(card.face) }
                }
                Row {
                    x: 108
                    anchors.verticalCenter: parent.verticalCenter
                    Text {
                        objectName: "groupCardName"
                        width: Math.min(implicitWidth, 210)
                        height: 34
                        verticalAlignment: Text.AlignVCenter
                        text: card.title
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.text
                        font { pixelSize: 18; weight: Font.DemiBold }
                    }
                    IconButton {
                        objectName: "groupCardRename"
                        visible: card.group.mayRename ?? false
                        drawing: "pencil"
                        drawingSize: 16
                        text: Words.of("group.rename")
                        onClicked: card.leaveTo(card.renameChosen)
                    }
                }
            }
            Line {}
            Heading { text: Words.of("group.members", { count: card.group.total ?? 0 }) }
            Row {
                x: 20
                spacing: -8
                Repeater {
                    model: card.groups.members.slice(0, 7)
                    Rectangle {
                        id: member
                        required property var modelData
                        objectName: "groupFace " + modelData.id
                        width: 40
                        height: 40
                        radius: 20
                        color: Theme.card
                        Avatar {
                            anchors.centerIn: parent
                            width: 36
                            height: 36
                            name: member.modelData.name
                            source: member.modelData.avatar
                        }
                        HoverHandler { id: over; cursorShape: Qt.PointingHandCursor }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: card.leaveTo(() => card.personChosen(member.modelData.id)) }
                        ToolTip.visible: over.hovered
                        ToolTip.delay: 400
                        ToolTip.text: member.modelData.name || Theme.unnamed
                    }
                }
                AbstractButton {
                    id: more
                    objectName: "groupCardMembers"
                    width: 40
                    height: 40
                    text: Words.of("group.members", { count: card.group.total ?? 0 })
                    onClicked: card.leaveTo(() => card.pageChosen("members"))
                    background: Rectangle {
                        radius: 20
                        color: more.hovered ? Theme.hover : Theme.field
                        border { width: 2; color: more.visualFocus ? Theme.accent : Theme.card }
                    }
                    contentItem: Text {
                        text: "⋯"
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        color: Theme.text
                        font.pixelSize: 18
                    }
                }
            }
            Line { visible: pictures.items.length > 0 }
            Heading {
                visible: pictures.items.length > 0
                text: Words.of("shared.pictures")
            }
            Row {
                visible: pictures.items.length > 0
                x: 20
                spacing: 8
                Repeater {
                    model: pictures.items
                    Rectangle {
                        id: tile
                        required property var modelData
                        objectName: "groupPicture " + modelData.localId
                        width: 79
                        height: 79
                        radius: 8
                        color: Theme.field
                        Image {
                            readonly property real sharp: Screen.devicePixelRatio
                            anchors.fill: parent
                            source: tile.modelData.source ? tile.modelData.source + "?fill&radius=" + Math.round(8 * sharp) : ""
                            sourceSize: Qt.size(Math.round(width * sharp), Math.round(height * sharp))
                        }
                        Icon {
                            visible: tile.modelData.film
                            anchors.centerIn: parent
                            name: "play"
                            color: "#ffffff"
                        }
                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: card.sharedChosen(pictures, tile.modelData) }
                    }
                }
            }
            Line {}
            Column {
                width: parent.width
                Entry {
                    objectName: "groupCardBoard"
                    drawing: "note"
                    text: Words.of("board.title")
                    onClicked: card.leaveTo(() => card.pageChosen("board"))
                }
                Entry {
                    objectName: "groupCardManage"
                    visible: card.group.manages ?? false
                    drawing: "sliders"
                    text: Words.of("group.manage")
                    onClicked: card.leaveTo(() => card.pageChosen("settings"))
                }
                Entry {
                    objectName: "groupCardLeave"
                    visible: card.group.id !== undefined
                    drawing: "out"
                    danger: true
                    text: Words.of("group.leave")
                    onClicked: card.leaveTo(card.leaveChosen)
                }
            }
        }
    }
}
