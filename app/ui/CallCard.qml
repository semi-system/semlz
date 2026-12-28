import QtQuick

// A call that is over, inside a bubble.
Item {
    id: card

    property string title
    property string detail
    property bool video
    property bool missed
    // Whether the button is there.
    property bool canCall
    property real room
    signal callChosen()

    implicitWidth: Math.min(room, 56 + Math.max(titleText.implicitWidth, detailText.implicitWidth) + (canCall ? 52 : 0))
    implicitHeight: 44

    Rectangle {
        width: 44
        height: 44
        radius: 22
        color: card.missed ? Theme.error : Theme.accent
        Icon {
            anchors.centerIn: parent
            name: card.video ? "camera" : "call"
            color: Theme.accentText
        }
    }
    Column {
        anchors { left: parent.left; leftMargin: 56; right: parent.right; rightMargin: card.canCall ? 48 : 0; verticalCenter: parent.verticalCenter }
        spacing: 2

        Text {
            id: titleText
            objectName: "callTitle"
            width: parent.width
            text: card.title
            elide: Text.ElideRight
            color: card.missed ? Theme.error : Theme.text
            font { pixelSize: 15; weight: Font.DemiBold }
        }
        Text {
            id: detailText
            objectName: "callDetail"
            visible: text !== ""
            width: parent.width
            text: card.detail
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
    }
    IconButton {
        objectName: "callBack"
        visible: card.canCall
        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
        drawing: card.video ? "camera" : "call"
        text: Words.of(card.video ? "call.startVideo" : "call.start")
        onClicked: card.callChosen()
    }
}
