import QtQuick
import QtQuick.Controls.Basic

// Which conversations the list shows.
Item {
    id: tabs

    required property ConversationModel conversations
    readonly property var label: conversations.labels.find(label => String(label.id) === conversations.filter)

    signal labelsChosen()

    height: 34

    component Tab: AbstractButton {
        id: tab
        property bool current
        height: tabs.height
        contentItem: Text {
            text: tab.text
            textFormat: Text.PlainText
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
            color: tab.current ? Theme.accent : tab.hovered || tab.visualFocus ? Theme.text : Theme.dim
            font { pixelSize: 13; weight: tab.current ? Font.DemiBold : Font.Normal }
        }
        background: Rectangle {
            visible: tab.current || tab.visualFocus
            y: tab.height - 4
            height: 2
            radius: 1
            color: Theme.accent
        }
    }

    Row {
        x: 20
        spacing: 18

        Tab {
            objectName: "tab all"
            text: Words.of("chats.all")
            current: tabs.conversations.filter === ""
            onClicked: tabs.conversations.filter = ""
        }
        Tab {
            objectName: "tab unread"
            text: Words.of("chats.unread")
            current: tabs.conversations.filter === "unread"
            onClicked: tabs.conversations.filter = "unread"
        }
    }
    Tab {
        id: choose
        objectName: "tab label"
        visible: tabs.conversations.labels.length > 0
        anchors { right: parent.right; rightMargin: 20 }
        width: Math.min(implicitWidth, tabs.width - 180)
        rightPadding: 16
        text: tabs.label?.name ?? Words.of("chats.labels")
        current: tabs.label !== undefined
        onClicked: choice.active = true

        Icon {
            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
            name: "down"
            size: 11
            color: choose.current ? Theme.accent : Theme.dim
        }
    }
    Loader {
        id: choice
        active: false
        sourceComponent: PopupMenu {
            x: tabs.width - width - 12
            y: tabs.height
            visible: true
            onClosed: choice.active = false
            actions: tabs.conversations.labels.map(label => ({
                name: "show label " + label.id, icon: "tag", ink: label.color, text: label.name, ticked: label === tabs.label,
                run: () => tabs.conversations.filter = label === tabs.label ? "" : String(label.id)
            })).concat([{ name: "edit labels", icon: "sliders", text: Words.of("labels.edit"), run: () => tabs.labelsChosen() }])
        }
    }
}
