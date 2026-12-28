import QtQuick
import QtQuick.Controls.Basic

// Which conversations the list shows.
Item {
    id: tabs

    required property ConversationModel conversations
    readonly property var label: conversations.labels.find(label => String(label.id) === conversations.filter)

    readonly property bool atHidden: conversations.filter === "hidden"

    signal labelsChosen()
    signal pinChosen()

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

    Item {
        visible: tabs.atHidden
        anchors { fill: parent; leftMargin: 20; rightMargin: 12 }

        Text {
            anchors { left: parent.left; right: change.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
            text: Words.of("hidden.title")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.accent
            font { pixelSize: 13; weight: Font.DemiBold }
        }
        IconButton {
            id: change
            objectName: "changeHiddenPin"
            anchors { right: leave.left; verticalCenter: parent.verticalCenter }
            width: 30
            height: 30
            drawing: "pencil"
            drawingSize: 16
            text: Words.of("hidden.change")
            onClicked: tabs.pinChosen()
        }
        IconButton {
            id: leave
            objectName: "closeHidden"
            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
            width: 30
            height: 30
            drawing: "close"
            drawingSize: 16
            text: Words.of("hidden.close")
            onClicked: tabs.conversations.closeHidden()
        }
    }
    Row {
        visible: !tabs.atHidden
        x: 20
        spacing: 16

        Tab {
            objectName: "tab all"
            text: Words.of(tabs.conversations.twoBoxes ? "chats.first" : "chats.all")
            current: tabs.conversations.filter === ""
            onClicked: tabs.conversations.filter = ""
        }
        Tab {
            objectName: "tab aside"
            visible: tabs.conversations.twoBoxes
            text: tabs.conversations.asideUnread > 0 ? Words.of("chats.asideUnread", { count: tabs.conversations.asideUnread }) : Words.of("chats.aside")
            current: tabs.conversations.filter === "aside"
            onClicked: tabs.conversations.filter = "aside"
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
        visible: !tabs.atHidden && tabs.conversations.labels.length > 0
        anchors { right: parent.right; rightMargin: 20 }
        width: Math.min(implicitWidth, tabs.width - (tabs.conversations.twoBoxes ? 240 : 180))
        rightPadding: 16
        text: tabs.label?.name ?? Words.of("chats.labels")
        current: tabs.label !== undefined
        onPressed: turn.press()
        onClicked: if (turn.opens()) choice.active = true

        Turn { id: turn; open: choice.active }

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
