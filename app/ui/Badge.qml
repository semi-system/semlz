import QtQuick

Rectangle {
    property int count
    // Of something that should not call for attention.
    property bool quiet

    visible: count > 0
    width: Math.max(height, number.implicitWidth + 10)
    height: 18
    radius: 9
    color: quiet ? Theme.dim : Theme.alert

    Text {
        id: number
        anchors.centerIn: parent
        text: parent.count > 99 ? "99+" : parent.count
        textFormat: Text.PlainText
        color: parent.quiet ? Theme.sidebar : "#ffffff"
        font { pixelSize: 11; weight: Font.DemiBold }
    }
}
