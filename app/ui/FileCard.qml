import QtQuick

// A file, a sound or a page inside a bubble.
Item {
    id: card

    property string icon: "file"
    // Someone's picture instead of the drawing, for `title`.
    property bool person
    property string face
    property string title
    property string detail
    property real room
    // While the file is being sent, otherwise negative.
    property real progress: -1
    signal stopChosen()

    implicitWidth: Math.min(room, 56 + Math.max(titleText.implicitWidth, detailText.implicitWidth))
    implicitHeight: 44

    Loader {
        active: card.person
        sourceComponent: Avatar {
            name: card.title
            source: card.face
        }
    }
    Rectangle {
        visible: !card.person
        width: 44
        height: 44
        radius: 9
        color: Theme.accent

        Icon {
            visible: card.progress < 0
            anchors.centerIn: parent
            name: card.icon
            color: Theme.accentText
        }
        Loader {
            active: card.progress >= 0
            anchors.fill: parent
            sourceComponent: SendingRing {
                progress: card.progress
                onClicked: card.stopChosen()
            }
        }
    }
    Column {
        anchors { left: parent.left; leftMargin: 56; right: parent.right; verticalCenter: parent.verticalCenter }
        spacing: 2

        Text {
            id: titleText
            width: parent.width
            text: card.title
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
            color: Theme.text
            font { pixelSize: 15; weight: Font.DemiBold }
        }
        Text {
            id: detailText
            visible: text !== ""
            width: parent.width
            text: card.detail
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
    }
}
