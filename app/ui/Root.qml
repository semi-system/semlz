import QtQuick

// Either the messages or the login screen.
Item {
    id: root

    required property AccountController accounts
    required property LoginController login
    required property ConversationModel conversations
    required property MessageModel messages

    // Set while someone with an account on this machine is at the login screen.
    property bool wantsLogin
    property string renew
    readonly property bool atLogin: accounts.current === "" || wantsLogin

    function askToLogIn(account) {
        renew = account;
        wantsLogin = true;
    }

    Connections {
        target: root.login
        function onFinished() { root.wantsLogin = false }
    }
    Loader {
        anchors.fill: parent
        active: !root.atLogin
        sourceComponent: ChatView {
            accounts: root.accounts
            conversations: root.conversations
            messages: root.messages
            onLoginChosen: root.askToLogIn(root.accounts.current)
            onSignedOutHere: root.askToLogIn("")
        }
    }
    Loader {
        anchors.fill: parent
        active: root.atLogin
        sourceComponent: Login {
            login: root.login
            renew: root.accounts.current === "" ? "" : root.renew
            renewName: root.accounts.name
            canGoBack: root.accounts.current !== ""
            keysInFile: root.accounts.keysInFile
            onBack: root.wantsLogin = false
        }
    }
}
