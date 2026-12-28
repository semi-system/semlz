import QtQuick

// Someone's picture, or their first letter until it is there.
Rectangle {
    id: avatar

    required property string name
    // As the models give it, or empty.
    property string source
    readonly property bool isNotes: source === "notes"

    implicitWidth: 44
    implicitHeight: 44
    radius: width / 2
    color: isNotes ? "#2f7de1" : picture.status === Image.Ready ? "transparent" : Theme.avatars[Names.tint(name, Theme.avatars.length)]

    Text {
        anchors.centerIn: parent
        visible: !avatar.isNotes && picture.status !== Image.Ready
        text: Names.initial(avatar.name)
        textFormat: Text.PlainText
        color: "#ffffff"
        font.pixelSize: avatar.width * 0.4
        font.weight: Font.DemiBold
    }
    Icon {
        anchors.centerIn: parent
        visible: avatar.isNotes
        name: "folder"
        size: Math.round(avatar.width * 0.54)
        color: "#ffffff"
    }
    Image {
        id: picture
        readonly property int side: Math.round(avatar.width * Screen.devicePixelRatio)
        anchors.fill: parent
        // Not `isNotes`, which may still be that of the one before.
        source: avatar.source && avatar.source !== "notes" ? avatar.source + "?fill&radius=" + side : ""
        sourceSize: Qt.size(side, side)
    }
}
