import QtQuick
import QtQuick.Controls.Basic

ListView {
    id: list

    property string currentKey
    // Whether someone is looking at the current conversation, so that nothing in it is unread.
    property bool reading
    signal chosen(string key)

    clip: true
    reuseItems: true
    spacing: 2
    boundsBehavior: Flickable.StopAtBounds
    ScrollBar.vertical: ScrollBar {}

    delegate: Item {
        id: row

        required property string key
        required property string title
        required property string preview
        required property string time
        required property int unread
        required property string avatar
        readonly property string shownTitle: title || Theme.unnamed
        readonly property bool current: key === list.currentKey
        readonly property int news: current && list.reading ? 0 : unread

        width: ListView.view.width
        height: Preferences.compactList ? 54 : 68

        Rectangle {
            anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
            radius: 11
            color: row.current ? Theme.selected : hover.hovered ? Theme.hover : "transparent"
        }
        HoverHandler { id: hover }
        TapHandler { onTapped: list.chosen(row.key) }

        Avatar {
            id: face
            name: row.shownTitle
            source: row.avatar
            width: Preferences.compactList ? 36 : 44
            height: width
            anchors { left: parent.left; leftMargin: 18; verticalCenter: parent.verticalCenter }
        }
        Text {
            id: titleText
            text: row.shownTitle
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 15; weight: row.news > 0 ? Font.DemiBold : Font.Normal }
            anchors { left: face.right; leftMargin: 12; right: timeText.left; rightMargin: 8; bottom: parent.verticalCenter; bottomMargin: 2 }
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
            text: row.preview
            textFormat: Text.PlainText
            elide: Text.ElideRight
            maximumLineCount: 1
            color: row.news > 0 ? Theme.text : Theme.dim
            font.pixelSize: 13
            anchors { left: titleText.left; right: badge.visible ? badge.left : parent.right; rightMargin: badge.visible ? 8 : 20; top: parent.verticalCenter; topMargin: 4 }
        }
        Badge {
            id: badge
            count: row.news
            anchors { right: parent.right; rightMargin: 20; top: parent.verticalCenter; topMargin: 4 }
        }
    }
}
