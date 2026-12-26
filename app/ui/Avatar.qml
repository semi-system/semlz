import QtQuick

Rectangle {
    id: avatar

    required property string name

    implicitWidth: 44
    implicitHeight: 44
    radius: width / 2
    color: Theme.avatars[Names.tint(name, Theme.avatars.length)]

    Text {
        anchors.centerIn: parent
        text: Names.initial(avatar.name)
        textFormat: Text.PlainText
        color: "#ffffff"
        font.pixelSize: avatar.width * 0.4
        font.weight: Font.DemiBold
    }
}
