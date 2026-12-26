import QtQuick
import QtQuick.Controls.Basic

ListView {
    id: list

    property string currentKey
    signal chosen(string key)

    clip: true
    reuseItems: true
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}

    delegate: Rectangle {
        id: row

        required property string key
        required property string title
        required property string preview
        required property string time
        required property int unread
        readonly property string shownTitle: title || Theme.unnamed

        width: ListView.view.width
        height: 64
        color: key === list.currentKey ? Theme.selected : hover.hovered ? Theme.hover : "transparent"

        HoverHandler { id: hover }
        TapHandler { onTapped: list.chosen(row.key) }

        Avatar {
            id: avatar
            name: row.shownTitle
            anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
        }
        Text {
            id: titleText
            text: row.shownTitle
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 15; weight: row.unread > 0 ? Font.DemiBold : Font.Normal }
            anchors { left: avatar.right; leftMargin: 10; right: timeText.left; rightMargin: 8; bottom: parent.verticalCenter; bottomMargin: 1 }
        }
        Text {
            id: timeText
            text: row.time
            textFormat: Text.PlainText
            color: Theme.dim
            font.pixelSize: 12
            anchors { right: parent.right; rightMargin: 12; baseline: titleText.baseline }
        }
        Text {
            text: row.preview
            textFormat: Text.PlainText
            elide: Text.ElideRight
            maximumLineCount: 1
            color: row.unread > 0 ? Theme.text : Theme.dim
            font.pixelSize: 13
            anchors { left: titleText.left; right: badge.visible ? badge.left : parent.right; rightMargin: badge.visible ? 8 : 12; top: parent.verticalCenter; topMargin: 3 }
        }
        Rectangle {
            id: badge
            visible: row.unread > 0
            width: Math.max(height, count.implicitWidth + 10)
            height: 18
            radius: 9
            color: Theme.alert
            anchors { right: parent.right; rightMargin: 12; top: parent.verticalCenter; topMargin: 3 }

            Text {
                id: count
                anchors.centerIn: parent
                text: row.unread > 99 ? "99+" : row.unread
                textFormat: Text.PlainText
                color: Theme.accentText
                font { pixelSize: 11; weight: Font.DemiBold }
            }
        }
    }
}
