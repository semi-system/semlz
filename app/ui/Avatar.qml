import QtQuick

// Someone's picture, or their first letter until it is there.
Rectangle {
    id: avatar

    required property string name
    // As the models give it, or empty.
    property string source

    implicitWidth: 44
    implicitHeight: 44
    radius: width / 2
    color: picture.status === Image.Ready ? "transparent" : Theme.avatars[Names.tint(name, Theme.avatars.length)]

    Text {
        anchors.centerIn: parent
        visible: picture.status !== Image.Ready
        text: Names.initial(avatar.name)
        textFormat: Text.PlainText
        color: "#ffffff"
        font.pixelSize: avatar.width * 0.4
        font.weight: Font.DemiBold
    }
    Image {
        id: picture
        readonly property int side: Math.round(avatar.width * Screen.devicePixelRatio)
        anchors.fill: parent
        source: avatar.source ? avatar.source + "?fill&radius=" + side : ""
        sourceSize: Qt.size(side, side)
    }
}
