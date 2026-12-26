import QtQuick

Window {
    id: window

    required property AccountController accounts
    required property LoginController login
    required property ConversationModel conversations
    required property MessageModel messages
    property string theme
    // Measurements run beside other work, so their window leaves the keyboard alone.
    property bool passive

    width: 1100
    height: 740
    minimumWidth: 760
    minimumHeight: 560
    title: Application.displayName
    color: Theme.window
    flags: passive ? Qt.Window | Qt.WindowDoesNotAcceptFocus : Qt.Window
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
