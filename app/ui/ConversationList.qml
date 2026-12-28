import QtQuick
import QtQuick.Controls.Basic

ListView {
    id: list

    property string currentKey
    // Whether someone is looking at the current conversation, so that nothing in it is unread.
    property bool reading
    required property ConversationModel conversations
    property Presence presence: null
    signal chosen(string key)
    signal clearChosen(string key)
    signal labelsChosen()
    signal pinNeeded(string key)

    clip: true
    reuseItems: true
    spacing: 2
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: SmoothBar {}

    delegate: Item {
        id: row

        required property string key
        required property string title
        required property string preview
        required property string time
        required property int unread
        required property string avatar
        required property bool pinned
        required property bool marked
        required property bool aside
        required property bool muted
        required property int label
        required property string labelColor
        required property bool hidden
        required property int lifetime
        readonly property string shownTitle: title || Theme.unnamed
        readonly property bool current: key === list.currentKey
        readonly property int news: current && list.reading ? 0 : unread

        width: ListView.view.width
        height: Preferences.compactList ? 54 : 68

        Rectangle {
            anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
            radius: 11
            color: row.current ? Theme.selected : hover.hovered || (menu.active && menu.conversation.key === row.key) ? Theme.hover : "transparent"
        }
        HoverHandler { id: hover }
        TapHandler { onTapped: list.chosen(row.key) }
        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: point => {
                menu.conversation = { key: row.key, pinned: row.pinned, muted: row.muted, label: row.label, hidden: row.hidden, aside: row.aside, lifetime: row.lifetime, unread: row.news > 0 || row.marked };
                menu.place = row.mapToItem(list, point.position);
                menu.active = false;
                menu.active = true;
            }
        }

        Avatar {
            id: face
            name: row.shownTitle
            source: row.avatar
            width: Preferences.compactList ? 36 : 44
            height: width
            anchors { left: parent.left; leftMargin: 18; verticalCenter: parent.verticalCenter }

            // Somebody who is here now.
            Rectangle {
                objectName: "here " + row.key
                visible: (list.presence?.revision ?? -1) >= 0 && list.presence.isHere(row.key)
                anchors { right: parent.right; bottom: parent.bottom }
                width: 13
                height: 13
                radius: 6.5
                color: "#3fb950"
                border { width: 2; color: row.current ? Theme.selected : Theme.sidebar }
            }
        }
        Text {
            id: titleText
            text: row.shownTitle
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 15; weight: row.news > 0 || row.marked ? Font.DemiBold : Font.Normal }
            anchors { left: face.right; leftMargin: 12; right: silent.visible ? silent.left : timeText.left; rightMargin: silent.visible ? 4 : 8; bottom: parent.verticalCenter; bottomMargin: 2 }
        }
        Icon {
            id: silent
            visible: row.muted
            name: "bellOff"
            size: 14
            anchors { right: timeText.left; rightMargin: 6; verticalCenter: titleText.verticalCenter }
        }
        Icon {
            id: tag
            visible: row.labelColor !== ""
            name: "tag"
            size: 15
            color: row.labelColor || Theme.dim
            anchors { left: titleText.left; verticalCenter: previewText.verticalCenter }
        }
        Text {
            id: timeText
            text: row.time
            textFormat: Text.PlainText
            color: Theme.dim
            font.pixelSize: 12
            anchors { right: parent.right; rightMargin: 20; baseline: titleText.baseline }
        }
        Text {
            id: previewText
            text: row.preview
            textFormat: Text.PlainText
            elide: Text.ElideRight
            maximumLineCount: 1
            color: row.news > 0 ? Theme.text : Theme.dim
            font.pixelSize: 13
            anchors { left: titleText.left; leftMargin: tag.visible ? 20 : 0; right: marks.left; rightMargin: marks.width > 0 ? 8 : 0; top: parent.verticalCenter; topMargin: 4 }
        }
        Row {
            id: marks
            height: 18
            spacing: 6
            anchors { right: parent.right; rightMargin: 20; top: parent.verticalCenter; topMargin: 4 }

            Icon {
                visible: row.pinned
                name: "pin"
                size: 15
                anchors.verticalCenter: parent.verticalCenter
            }
            Rectangle {
                visible: row.marked && row.news === 0
                anchors.verticalCenter: parent.verticalCenter
                width: 10
                height: 10
                radius: 5
                color: Theme.alert
            }
            Badge {
                count: row.news
                quiet: row.muted
            }
        }
    }
    // Created when asked for and gone when closed.
    Loader {
        id: menu
        property var conversation: ({ key: "" })
        property point place
        parent: list
        active: false
        sourceComponent: ConversationMenu {
            conversations: list.conversations
            conversation: menu.conversation
            x: Math.min(menu.place.x, list.width - 24)
            y: Math.max(8, Math.min(menu.place.y, list.height - height - 8))
            visible: true
            onClosed: menu.active = false
            onClearChosen: list.clearChosen(conversation.key)
            onLabelsChosen: list.labelsChosen()
            onPinNeeded: list.pinNeeded(conversation.key)
        }
    }
}
