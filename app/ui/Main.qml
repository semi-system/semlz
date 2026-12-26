import QtQuick

Window {
    id: window

    required property ConversationModel conversations
    required property MessageModel messages
    property string theme

    width: 1100
    height: 740
    minimumWidth: 640
    minimumHeight: 420
    title: Application.displayName
    color: Theme.window
    visible: true
    Component.onCompleted: Theme.choice = theme

    ChatView {
        objectName: "chat"
        anchors.fill: parent
        conversations: window.conversations
        messages: window.messages
    }
}
