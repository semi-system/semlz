import QtQuick

// For when the application cannot start.
Window {
    id: window

    required property string message
    property string theme

    width: 460
    height: 200
    title: Application.displayName
    color: Theme.window
    visible: true
    Component.onCompleted: Theme.choice = theme

    Text {
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 24 }
        text: window.message
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        lineHeight: 1.2
        color: Theme.text
        font.pixelSize: 15
    }
    ActionButton {
        anchors { right: parent.right; bottom: parent.bottom; margins: 20 }
        kind: "main"
        text: Words.of("app.close")
        onClicked: window.close()
    }
}
