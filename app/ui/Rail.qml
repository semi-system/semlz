import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: rail

    required property AccountController accounts
    // How many people want to become friends.
    property int requests
    signal signOutChosen()
    signal newAccountChosen()
    signal profileChosen()
    // "chats", "people" or "settings".
    property string section: "chats"

    implicitWidth: 64
    color: Theme.rail

    readonly property bool ended: accounts.status === AccountController.Expired || accounts.status === AccountController.Unavailable
    readonly property string statusText: {
        switch (accounts.status) {
        case AccountController.Online:
            return Words.of("status.online");
        case AccountController.Connecting:
            return Words.of("status.connecting");
        case AccountController.Offline:
            return Words.of("status.offline");
        case AccountController.Expired:
            return Words.of("status.signedOut");
        default:
            return Words.of("status.unreadable");
        }
    }

    // However many there are, what is below them stays where it can be reached.
    Flickable {
        id: people
        objectName: "accounts"
        readonly property real room: gear.y - sections.height - 26
        function showCurrent() {
            const place = rail.accounts.all.findIndex(one => one.account === rail.accounts.current);
            const face = faces.children[place];
            if (face)
                contentY = Math.max(0, Math.min(Math.max(face.y + face.height + 21 - height, contentY), face.y));
        }
        width: parent.width
        height: Math.min(contentHeight, room)
        contentHeight: faces.height + 21
        interactive: contentHeight > height
        clip: interactive
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: SmoothBar {}
        onHeightChanged: showCurrent()
        Connections {
            target: rail.accounts
            function onCurrentChanged() { Qt.callLater(people.showCurrent); }
        }

        Column {
            id: faces
            y: 13
            width: rail.width
            spacing: 12

            Repeater {
                model: rail.accounts.all

                AbstractButton {
                    id: person
                    required property var modelData
                    readonly property bool current: modelData.account === rail.accounts.current

                    objectName: current ? "me" : "other"
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: modelData.name || Theme.unnamed
                    contentItem: Avatar {
                        implicitWidth: 38
                        implicitHeight: 38
                        name: person.text
                        source: person.modelData.avatar
                    }
                    background: Rectangle {
                        radius: width / 2
                        anchors { fill: parent; margins: -3 }
                        color: "transparent"
                        border {
                            width: person.visualFocus || (person.current && (menu.active || rail.accounts.all.length > 1)) ? 2 : 0
                            color: Theme.accent
                        }
                    }
                    onPressed: turn.press()
                    onClicked: {
                        if (!current)
                            rail.accounts.current = modelData.account;
                        else if (turn.opens())
                            menu.active = true;
                    }

                    Badge {
                        anchors { right: parent.right; rightMargin: -6; top: parent.top; topMargin: -4 }
                        count: person.current ? 0 : person.modelData.unread
                    }
                }
            }
        }
    }

    Column {
        id: sections
        anchors { horizontalCenter: parent.horizontalCenter; top: people.bottom; topMargin: 13 }
        spacing: 8

        Repeater {
            model: [{ section: "chats", icon: "chat", title: Words.of("chats.title") }, { section: "people", icon: "people", title: Words.of("people.title") }]

            AbstractButton {
                id: place
                required property var modelData
                readonly property bool here: rail.section === modelData.section

                objectName: "section-" + modelData.section
                width: 46
                height: 46
                text: modelData.title
                onClicked: rail.section = modelData.section
                background: Rectangle {
                    radius: 11
                    color: place.here ? Theme.selected : place.hovered ? Theme.hover : "transparent"
                    border { width: place.visualFocus ? 2 : 0; color: Theme.accent }
                }
                ToolTip.visible: hovered
                ToolTip.delay: 600
                ToolTip.text: text

                Icon {
                    anchors.centerIn: parent
                    name: place.modelData.icon
                    size: 24
                    color: place.here ? Theme.accent : Theme.dim
                }
                Badge {
                    anchors { left: parent.right; leftMargin: -16; top: parent.top; topMargin: -3 }
                    count: place.modelData.section === "chats" ? rail.accounts.unread : rail.requests
                }
            }
        }
    }

    IconButton {
        id: gear
        objectName: "section-settings"
        readonly property bool here: rail.section === "settings"
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 14 }
        width: 46
        height: 46
        drawing: "sliders"
        drawingSize: 24
        text: Words.of("settings.title")
        ink: here ? Theme.accent : Theme.dim
        onClicked: rail.section = "settings"
        background: Rectangle {
            radius: 11
            color: gear.here ? Theme.selected : gear.hovered ? Theme.hover : "transparent"
            border { width: gear.visualFocus ? 2 : 0; color: Theme.accent }
        }
    }
    Turn { id: turn; open: menu.active }
    Loader {
        id: menu
        active: false
        sourceComponent: Popup {
            id: popup
            x: rail.width + 4
            y: 13
            width: 260
            padding: 16
            visible: true
            onClosed: menu.active = false
            background: Rectangle {
                radius: 14
                color: Theme.card
                border { width: 1; color: Theme.line }
            }
            contentItem: Column {
                spacing: 8

                Text {
                    width: parent.width
                    text: rail.accounts.name || Theme.unnamed
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.text
                    font { pixelSize: 16; weight: Font.DemiBold }
                }
                Text {
                    text: rail.statusText
                    color: Theme.dim
                    bottomPadding: 6
                    font.pixelSize: 13
                }
                ActionButton {
                    objectName: "editOwn"
                    visible: !rail.ended
                    width: parent.width
                    text: Words.of("own.title")
                    onClicked: {
                        popup.close();
                        rail.profileChosen();
                    }
                }
                ActionButton {
                    objectName: "addAccount"
                    width: parent.width
                    text: Words.of("account.add")
                    onClicked: {
                        popup.close();
                        rail.newAccountChosen();
                    }
                }
                ActionButton {
                    objectName: "signOut"
                    width: parent.width
                    text: rail.ended ? Words.of("account.deleteData") : Words.of("account.signOut")
                    onClicked: {
                        popup.close();
                        rail.signOutChosen();
                    }
                }
            }
        }
    }
}
