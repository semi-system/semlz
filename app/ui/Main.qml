import QtQuick

Window {
    id: window

    required property AppLock appLock
    required property AccountController accounts
    required property LoginController login
    required property ContactModel contacts
    required property ConversationModel conversations
    required property MessageModel messages
    required property CallController call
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
    onSceneGraphInvalidated: Theme.redrawn = !Theme.redrawn
    // The command line wins over what was chosen before.
    Binding {
        target: Theme
        property: "choice"
        value: window.theme || Preferences.theme
    }

    Root {
        anchors.fill: parent
        appLock: window.appLock
        accounts: window.accounts
        login: window.login
        contacts: window.contacts
        conversations: window.conversations
        messages: window.messages
        call: window.call
    }
}
