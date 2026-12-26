import QtQuick

Window {
    id: window

    required property AccountController accounts
    required property LoginController login
    required property ConversationModel conversations
    required property MessageModel messages
    property string theme

    width: 1100
    height: 740
    minimumWidth: 760
    minimumHeight: 560
    title: Application.displayName
    color: Theme.window
    visible: true
    Component.onCompleted: Theme.choice = theme

    Root {
        anchors.fill: parent
        accounts: window.accounts
        login: window.login
        conversations: window.conversations
        messages: window.messages
    }
}
