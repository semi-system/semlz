import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: rail

    required property AccountController accounts
    // How many people want to become friends.
    property int requests
    // "chats", "people" or "settings".
    property string section: "chats"
    signal accountChosen()

    implicitWidth: 64
    color: Theme.rail

    readonly property bool ended: accounts.status === AccountController.Expired || accounts.status === AccountController.Unavailable
    // The picture of the account that is shown.
    readonly property string face: accounts.all.find(entry => entry.account === accounts.current)?.avatar ?? ""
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

    // Whose messages are shown. The others are chosen in the settings, so that the places below never move.
    AbstractButton {
        id: me
        objectName: "me"
        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 13 }
        text: rail.accounts.name || Theme.unnamed
        contentItem: Avatar {
            implicitWidth: 38
            implicitHeight: 38
            name: me.text
            source: rail.face
        }
        background: Rectangle {
            radius: width / 2
            anchors { fill: parent; margins: -3 }
            color: "transparent"
            border { width: me.visualFocus ? 2 : 0; color: Theme.accent }
        }
        ToolTip.visible: hovered
        ToolTip.delay: 600
        ToolTip.text: text
        onClicked: rail.accountChosen()

        // What waits in the other accounts.
        Badge {
            objectName: "unreadElsewhere"
            anchors { right: parent.right; rightMargin: -6; top: parent.top; topMargin: -4 }
            count: rail.accounts.all.reduce((sum, one) => one.account === rail.accounts.current ? sum : sum + one.unread, 0)
        }
    }

    Column {
        id: sections
        anchors { horizontalCenter: parent.horizontalCenter; top: me.bottom; topMargin: 21 }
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
}
