import QtQuick
import QtQuick.Controls.Basic

// What is behind a link, before it is sent.
Rectangle {
    id: card

    required property var page
    signal dismissed()

    height: 52
    radius: 10
    color: Theme.field

    Image {
        id: picture
        x: 8
        anchors.verticalCenter: parent.verticalCenter
        width: 36
        height: 36
        readonly property int side: Math.round(width * Screen.devicePixelRatio)
        source: card.page.picture ? card.page.picture + "?fill&radius=" + Math.round(6 * Screen.devicePixelRatio) : ""
        sourceSize: Qt.size(side, side)
        asynchronous: true
        visible: status === Image.Ready
    }
    Icon {
        anchors.centerIn: picture
        visible: !picture.visible
        name: "link"
        size: 20
        color: Theme.dim
    }
    Text {
        objectName: "linkTitle"
        anchors { left: picture.right; leftMargin: 10; right: cancel.left; rightMargin: 8 }
        y: 7
        text: card.page.title ?? ""
        textFormat: Text.PlainText
        maximumLineCount: 1
        elide: Text.ElideRight
        color: Theme.text
        font { pixelSize: 13; weight: Font.DemiBold }
    }
    Text {
        objectName: "linkDetail"
        anchors { left: picture.right; leftMargin: 10; right: cancel.left; rightMargin: 8 }
        y: 27
        // Where it leads comes first, because the page itself says the rest.
        text: [card.page.site, (card.page.description ?? "").replace(/\s+/g, " ")].filter(part => part).join(" · ")
        textFormat: Text.PlainText
        maximumLineCount: 1
        elide: Text.ElideRight
        color: Theme.dim
        font.pixelSize: 13
    }
    AbstractButton {
        id: cancel
        objectName: "dismissLink"
        anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
        width: 34
        height: 34
        text: Words.of("composer.noPreview")
        onClicked: card.dismissed()
        background: Rectangle {
            radius: 17
            color: cancel.hovered || cancel.visualFocus ? Theme.hover : "transparent"
        }
        Icon {
            anchors.centerIn: parent
            name: "close"
            size: 16
        }
    }
}
