import QtQuick

// Something to be done, with its day as on a calendar.
Item {
    id: card

    // `{month, day, when}`
    required property var moment
    property string title
    property real room

    implicitWidth: Math.min(room, 72 + Math.max(titleText.implicitWidth, whenText.implicitWidth))
    implicitHeight: 52

    Column {
        width: 52
        anchors.verticalCenter: parent.verticalCenter

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: card.moment.month ?? ""
            color: Theme.error
            font { pixelSize: 12; weight: Font.DemiBold }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: card.moment.day ?? ""
            color: Theme.text
            font.pixelSize: 25
        }
    }
    Rectangle {
        x: 58
        width: 1
        height: parent.height
        color: Theme.line
    }
    Column {
        anchors { left: parent.left; leftMargin: 72; right: parent.right; verticalCenter: parent.verticalCenter }
        spacing: 3

        Text {
            id: titleText
            width: parent.width
            text: card.title
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 15; weight: Font.DemiBold }
        }
        Text {
            id: whenText
            width: parent.width
            text: card.moment.when ?? ""
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
    }
}
