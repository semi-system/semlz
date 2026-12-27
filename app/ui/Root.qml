import QtQuick

// Either the messages or the login screen.
Item {
    id: root

    required property AccountController accounts
    required property LoginController login
    required property ContactModel contacts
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
        function onFinished(account) {
            root.accounts.current = account;
            root.wantsLogin = false;
        }
    }
    Connections {
        target: root.accounts
        function onFailed(task) {
            toast.show(task === AccountController.Deleting ? "Không xóa được dữ liệu. Tài khoản đã đăng xuất, hãy thử xóa lại."
                       : task === AccountController.ChangingSettings ? "Không đổi được cài đặt. Hãy thử lại."
                       : task === AccountController.SigningOut ? "Không đăng xuất được. Hãy thử lại."
                       : "Vẫn chưa mở được dữ liệu của tài khoản.");
        }
    }
    Connections {
        target: root.messages
        function onActionFailed(action) {
            toast.show(action === MessageModel.Recalling ? "Không thu hồi được tin này. Có thể tin đã gửi quá lâu."
                       : action === MessageModel.Hiding ? "Không xóa được tin này. Hãy thử lại."
                       : action === MessageModel.SendingFiles ? "Không gửi được: có tệp trống, quá 1 GB, hoặc không đọc được."
                       : action === MessageModel.Saving ? "Không tải được tệp. Hãy thử lại."
                       : "Không thả được cảm xúc. Hãy thử lại.");
        }
    }
    Connections {
        target: root.messages
        function onFileSaved(path) {
            toast.show("Đã lưu " + path.split(/[\\/]/).pop() + " vào thư mục Tải xuống", "Mở", () => root.messages.openFile(path));
        }
    }
    Connections {
        target: root.conversations
        function onChangeFailed() {
            toast.show("Không thay đổi được. Hãy kiểm tra kết nối rồi thử lại.");
        }
    }
    Loader {
        anchors.fill: parent
        active: !root.atLogin
        sourceComponent: ChatView {
            accounts: root.accounts
            contacts: root.contacts
            conversations: root.conversations
            messages: root.messages
            onLoginChosen: root.askToLogIn(root.accounts.current)
            onNewAccountChosen: root.askToLogIn("")
            onVoiceTroubled: trouble => toast.show(trouble === VoicePlayer.NoLoudspeaker ? "Không tìm thấy loa hoặc tai nghe."
                                                   : trouble === VoicePlayer.NoWords ? "Không nghe ra chữ nào trong tin này."
                                                   : trouble === VoicePlayer.CannotRead ? "Không chuyển thành chữ được. Hãy thử lại."
                                                   : "Không phát được tin thoại này.")
            onReminderRefused: toast.show("Không lưu được nhắc hẹn. Hãy thử lại.")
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
    Toast {
        id: toast
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 90 }
    }
}
