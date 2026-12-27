import QtQuick

// A short word about something that went wrong. It leaves by itself.
Rectangle {
    id: toast

    property string text
    // What can be done about it, if anything.
    property string actionText
    property var action

    function show(message, name, run) {
        text = message;
        actionText = name ?? "";
        action = run;
        away.restart();
    }

    objectName: "toast"
    visible: text !== ""
    z: 10
    width: Math.min(label.implicitWidth + 40 + (button.visible ? button.width + 8 : 0), parent.width - 40)
    height: Math.max(label.implicitHeight + 24, button.visible ? 52 : 0)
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
        anchors { left: parent.left; leftMargin: 20; verticalCenter: parent.verticalCenter }
        width: parent.width - 40 - (button.visible ? button.width + 8 : 0)
        text: toast.text
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        horizontalAlignment: Text.AlignHCenter
        color: Theme.text
        font.pixelSize: 14
    }
    ActionButton {
        id: button
        objectName: "toastAction"
        visible: toast.actionText !== ""
        anchors { right: parent.right; rightMargin: 10; verticalCenter: parent.verticalCenter }
        kind: "link"
        text: toast.actionText
        onClicked: {
            toast.text = "";
            toast.action();
        }
    }
}
