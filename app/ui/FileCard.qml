import QtQuick

// A file, a sound or a page inside a bubble.
Item {
    id: card

    property string icon: "file"
    // Someone's picture instead of the drawing, for `title`.
    property bool person
    property string face
    // A small picture instead of the drawing, for a page.
    property string picture
    // In one line, whatever a page may have put into it.
    property string title
    property string detail
    property real room
    // While the file is being sent, otherwise negative.
    property real progress: -1
    signal stopChosen()
    // Whether there are buttons for having the file on this computer, and whether it is there.
    property bool keepable
    property bool saved
    signal saveChosen()
    signal folderChosen()
    readonly property real tools: buttons.active ? 76 : 0

    implicitWidth: Math.min(room, 56 + tools + Math.max(titleText.implicitWidth, detailText.implicitWidth))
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
        color: small.status === Image.Ready ? "transparent" : Theme.accent

        Icon {
            visible: card.progress < 0 && small.status !== Image.Ready
            anchors.centerIn: parent
            name: card.icon
            color: Theme.accentText
        }
        Image {
            id: small
            readonly property int side: Math.round(width * Screen.devicePixelRatio)
            anchors.fill: parent
            source: card.picture ? card.picture + "?fill&radius=" + Math.round(9 * Screen.devicePixelRatio) : ""
            sourceSize: Qt.size(side, side)
            visible: status === Image.Ready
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
        anchors { left: parent.left; leftMargin: 56; right: parent.right; rightMargin: card.tools; verticalCenter: parent.verticalCenter }
        spacing: 2

        Text {
            id: titleText
            objectName: "cardTitle"
            width: parent.width
            text: card.title.replace(/\s+/g, " ").trim()
            maximumLineCount: 1
            textFormat: Text.PlainText
            elide: card.icon === "file" ? Text.ElideMiddle : Text.ElideRight
            color: Theme.text
            font { pixelSize: 15; weight: Font.DemiBold }
        }
        Text {
            id: detailText
            visible: text !== ""
            width: parent.width
            text: card.saved ? [card.detail, Words.of("files.here")].filter(part => part).join(" · ") : card.detail
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
    }
    Loader {
        id: buttons
        active: card.keepable && card.progress < 0
        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
        sourceComponent: Row {
            IconButton {
                objectName: "cardFolder"
                drawing: "folder"
                drawingSize: 18
                text: Words.of("message.showInFolder")
                onClicked: card.folderChosen()
            }
            IconButton {
                objectName: "cardSave"
                drawing: "save"
                drawingSize: 18
                text: Words.of("message.save")
                onClicked: card.saveChosen()
            }
        }
    }
}
