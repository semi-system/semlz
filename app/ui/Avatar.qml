import QtQuick

Rectangle {
    id: avatar

    required property string name

    implicitWidth: 44
    implicitHeight: 44
    radius: width / 2
    color: Theme.avatars[name.length % Theme.avatars.length]

    Text {
        anchors.centerIn: parent
        text: avatar.name.trim().charAt(0).toUpperCase()
        textFormat: Text.PlainText
        color: "#ffffff"
        font.pixelSize: avatar.width * 0.42
        font.weight: Font.DemiBold
    }
}
