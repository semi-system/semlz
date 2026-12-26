import QtQuick

// A short word about something that went wrong. It leaves by itself.
Rectangle {
    id: toast

    property string text

    function show(message) {
        text = message;
        away.restart();
    }

    objectName: "toast"
    visible: text !== ""
    z: 10
    width: Math.min(label.implicitWidth + 40, parent.width - 40)
    height: label.implicitHeight + 24
    radius: 10
    color: Theme.card
    border { width: 1; color: Theme.line }

    Timer {
        id: away
        interval: 6000
        onTriggered: toast.text = ""
    }
    Text {
        id: label
        anchors.centerIn: parent
        width: parent.width - 40
        text: toast.text
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        horizontalAlignment: Text.AlignHCenter
        color: Theme.text
        font.pixelSize: 14
    }
}
