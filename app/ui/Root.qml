import QtQuick

// Either the messages or the login screen.
Item {
    id: root

    required property AppLock appLock
    required property AccountController accounts
    required property LoginController login
    required property ContactModel contacts
    required property ConversationModel conversations
    required property MessageModel messages
    required property CallController call

    // Set while someone with an account on this machine is at the login screen.
    property bool wantsLogin
    property string renew
    readonly property bool isOpen: appLock.known && !appLock.locked
    readonly property bool atLogin: accounts.current === "" || wantsLogin

    // While the login page is made anew.
    property bool startsAgain

    // Whoever asks is about to go away together with the messages, and has to be done first.
    function askToLogIn(account) {
        Qt.callLater(() => {
            root.renew = account;
            root.wantsLogin = true;
        });
    }

    Connections {
        target: root.login
        function onFinished(account) {
            root.accounts.current = account;
            root.wantsLogin = false;
        }
    }
    Connections {
        target: root.accounts
        function onFailed(task) {
            toast.show(task === AccountController.Deleting ? Words.of("account.failed.delete")
                       : task === AccountController.ChangingSettings ? Words.of("account.failed.settings")
                       : task === AccountController.SigningOut ? Words.of("account.failed.signOut")
                       : Words.of("account.failed.open"));
        }
    }
    Connections {
        target: root.messages
        function onActionFailed(action) {
            toast.show(action === MessageModel.Recalling ? Words.of("message.failed.recall")
                       : action === MessageModel.Hiding ? Words.of("message.failed.hide")
                       : action === MessageModel.SendingFiles ? Words.of("message.failed.files")
                       : action === MessageModel.Copying ? Words.of("message.failed.copy")
                       : action === MessageModel.Saving ? Words.of("message.failed.save")
                       : action === MessageModel.Forwarding ? Words.of("message.failed.forward")
                       : action === MessageModel.SendingContact ? Words.of("message.failed.contact")
                       : action === MessageModel.Translating ? Words.of("message.failed.translate")
                       : action === MessageModel.TranslatingAll ? Words.of("message.failed.translateAll")
                       : action === MessageModel.Encrypting ? Words.of("encryption.failed")
                       : action === MessageModel.Finding ? Words.of("message.failed.find")
                       : Words.of("message.failed.react"));
        }
        function onForwarded() {
            toast.show(Words.of("forward.done"));
        }
    }
    function tellOfFile(path) {
        const way = path.split(/[\\/]/);
        toast.show(Words.of("files.saved", { name: way.pop(), folder: way.pop() }), Words.of("app.open"), () => root.messages.openFile(path));
    }
    Connections {
        target: root.messages
        function onFileSaved(path) { root.tellOfFile(path); }
    }
    Component.onCompleted: {
        if (Support.takeCrash())
            toast.show(Words.of("crash.before"), Words.of("crash.save"), () => Support.saveLog(Support.placeForLog()));
    }
    Connections {
        target: Support
        function onLogSaved(path) { root.tellOfFile(path); }
        function onLogNotSaved() { toast.show(Words.of("settings.report.notSaved")); }
    }
    Connections {
        target: root.conversations
        function onChangeFailed() {
            toast.show(Words.of("chats.changeFailed"));
        }
        function onLifetimeRefused() {
            toast.show(Words.of("chats.lifetimeRefused"));
        }
    }
    Connections {
        target: root.call
        function onFailed() {
            toast.show(Words.of("call.failed"));
        }
    }
    Loader {
        anchors.fill: parent
        active: root.isOpen && !root.atLogin
        sourceComponent: ChatView {
            appLock: root.appLock
            accounts: root.accounts
            contacts: root.contacts
            conversations: root.conversations
            messages: root.messages
            call: root.call
            onLoginChosen: root.askToLogIn(root.accounts.current)
            onNewAccountChosen: root.askToLogIn("")
            onVoiceTroubled: trouble => toast.show(trouble === VoicePlayer.NoLoudspeaker ? Words.of("voice.none")
                                                   : trouble === VoicePlayer.NoWords ? Words.of("voice.noWords")
                                                   : trouble === VoicePlayer.CannotRead ? Words.of("voice.cannotRead")
                                                   : Words.of("voice.cannotPlay"))
            onRecordingTroubled: trouble => toast.show(Words.of(trouble === VoiceRecorder.NoMicrophone ? "voice.noMicrophone"
                                                                : trouble === VoiceRecorder.TooShort ? "voice.tooShort" : "voice.notSent"))
            onToldOf: key => toast.show(Words.of(key))
            onScreenTroubled: toast.show(Words.of("screen.refused"))
            onReminderRefused: toast.show(Words.of("reminder.failed"))
            onPinRefused: toast.show(Words.of("pin.failed"))
            onSignedOutHere: root.askToLogIn("")
        }
    }
    // It was seen once that the page stopped halfway, with everything in one corner. Nobody can leave such a page.
    Timer {
        interval: 1000
        repeat: true
        running: entrance.active && !(entrance.item?.begun ?? false)
        onTriggered: {
            root.startsAgain = true;
            Qt.callLater(() => root.startsAgain = false);
        }
    }
    Loader {
        id: entrance
        anchors.fill: parent
        active: root.isOpen && root.atLogin && !root.startsAgain
        sourceComponent: Login {
            login: root.login
            renew: root.accounts.current === "" ? "" : root.renew
            renewName: root.accounts.name
            canGoBack: root.accounts.current !== ""
            keysInFile: root.accounts.keysInFile
            onBack: root.wantsLogin = false
        }
    }
    Loader {
        anchors.fill: parent
        focus: active
        active: root.appLock.known && root.appLock.locked
        sourceComponent: LockScreen {
            appLock: root.appLock
        }
    }
    Shortcut {
        enabled: root.appLock.enabled && !root.appLock.locked
        sequence: "Ctrl+L"
        onActivated: root.appLock.lock()
    }
    Toast {
        id: toast
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 90 }
    }
}
