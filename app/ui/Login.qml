import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: view

    required property LoginController login
    // The account to sign in again, if there is one, and its name.
    property string renew
    property string renewName
    property bool canGoBack
    property bool keysInFile
    property string mode: "code"
    signal back()

    readonly property bool byCode: mode === "code"
    readonly property bool busy: login.state === LoginController.Requesting

    color: Theme.window

    function show(newMode) {
        if (newMode === mode)
            return;
        mode = newMode;
        login.cancel();
        password.clear();
        if (byCode)
            login.startCode(renew);
        else
            phone.forceActiveFocus();
    }
    function submit() {
        if (submitButton.enabled)
            login.startPassword(phone.text, password.text, renew);
    }
    function clock(seconds) {
        return Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0");
    }
    readonly property string problem: {
        if (login.state === LoginController.Limited)
            return "Bạn đã thử quá nhiều lần. " + (login.secondsLeft > 0 ? "Thử lại sau " + clock(login.secondsLeft) + "." : "Giờ có thể thử lại.");
        if (login.state === LoginController.Refused && byCode)
            return "Zalo không cấp mã (mã lỗi " + login.serverCode + "). Hãy thử lại sau ít phút, hoặc dùng số điện thoại.";
        if (login.state === LoginController.Refused) {
            switch (login.serverCode) {
            case 0:
                return "Zalo cần xác minh thêm mà Semlz chưa hỗ trợ. Hãy dùng mã QR.";
            case 18022:
            case 18060:
                return "Semlz cần được cập nhật để đăng nhập cách này. Hãy dùng mã QR.";
            default:
                return "Zalo từ chối đăng nhập (mã " + login.serverCode + "). Kiểm tra số điện thoại và mật khẩu, hoặc dùng mã QR.";
            }
        }
        if (login.state !== LoginController.Failed)
            return "";
        switch (login.error) {
        case LoginController.Network:
            return "Không tới được máy chủ Zalo. Kiểm tra mạng rồi thử lại.";
        case LoginController.Timeout:
            return "Zalo trả lời quá lâu. Hãy thử lại.";
        case LoginController.RateLimited:
            return "Bạn đã thử quá nhiều lần. Đợi vài phút rồi thử lại.";
        case LoginController.WrongAccount:
            return "Đây là một tài khoản khác. Hãy đăng nhập bằng tài khoản " + (renewName || "cũ") + ".";
        case LoginController.Unavailable:
            return "Không mở được dữ liệu cũ của tài khoản này trên máy. Mở khóa kho khóa của hệ thống rồi thử lại, hoặc xóa dữ liệu của tài khoản trên máy này.";
        default:
            return "Không đăng nhập được. Hãy thử lại.";
        }
    }

    Component.onCompleted: if (byCode && login.state === LoginController.Idle) login.startCode(renew)
    Component.onDestruction: login.cancel()

    Rectangle {
        id: side
        width: 232
        height: parent.height
        color: Theme.sidebar

        Text {
            x: 24
            y: 28
            text: Application.displayName
            textFormat: Text.PlainText
            color: Theme.text
            font { pixelSize: 24; weight: Font.Bold }
        }
        Text {
            x: 24
            y: 62
            text: "Đăng nhập bằng"
            color: Theme.dim
            font.pixelSize: 13
        }
        Column {
            x: 12
            y: 96
            spacing: 6

            Repeater {
                model: [{ mode: "code", icon: "code", title: "Mã QR", hint: "Quét bằng điện thoại" },
                        { mode: "password", icon: "phone", title: "Số điện thoại", hint: "Dùng mật khẩu Zalo" }]

                AbstractButton {
                    id: choice
                    required property var modelData
                    readonly property bool chosen: view.mode === modelData.mode

                    objectName: "mode-" + modelData.mode
                    text: modelData.title
                    width: 208
                    height: 58
                    onClicked: view.show(modelData.mode)

                    background: Rectangle {
                        radius: 10
                        color: choice.chosen ? Theme.selected : choice.hovered ? Theme.hover : "transparent"
                        border { width: choice.visualFocus ? 2 : 0; color: Theme.accent }
                    }
                    Icon {
                        x: 14
                        anchors.verticalCenter: parent.verticalCenter
                        name: choice.modelData.icon
                        color: choice.chosen ? Theme.accent : Theme.dim
                    }
                    Text {
                        x: 48
                        y: 10
                        text: choice.modelData.title
                        color: Theme.text
                        font { pixelSize: 15; weight: choice.chosen ? Font.DemiBold : Font.Normal }
                    }
                    Text {
                        x: 48
                        y: 32
                        text: choice.modelData.hint
                        color: Theme.dim
                        font.pixelSize: 12
                    }
                }
            }
        }
        ActionButton {
            visible: view.canGoBack
            objectName: "back"
            x: 14
            anchors { bottom: parent.bottom; bottomMargin: 18 }
            kind: "link"
            text: "Quay lại tin nhắn"
            onClicked: view.back()
        }
        Rectangle {
            anchors.right: parent.right
            width: 1
            height: parent.height
            color: Theme.line
        }
    }

    Item {
        anchors { left: side.right; right: parent.right; top: parent.top; bottom: warning.top }

        Column {
            objectName: "codePage"
            visible: view.byCode
            anchors.centerIn: parent
            spacing: 18

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(implicitWidth, 420)
                elide: Text.ElideRight
                text: view.login.state === LoginController.WaitingConfirm ? "Chào " + (view.login.scannedName || "bạn")
                      : view.login.state === LoginController.CodeEnded ? "Mã đã hết hạn" : "Quét mã để đăng nhập"
                textFormat: Text.PlainText
                color: Theme.text
                font { pixelSize: 22; weight: Font.DemiBold }
            }
            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 238
                height: 238
                radius: 16
                // Codes are dark on light. Phones have trouble with the reverse.
                color: code.visible ? "#ffffff" : Theme.field
                border { width: code.visible && !Theme.dark ? 1 : 0; color: Theme.line }

                Image {
                    id: code
                    objectName: "code"
                    anchors { fill: parent; margins: 14 }
                    visible: view.login.state === LoginController.WaitingScan
                    source: view.login.codeImage
                    fillMode: Image.PreserveAspectFit
                    smooth: false
                }
                Avatar {
                    anchors.centerIn: parent
                    visible: view.login.state === LoginController.WaitingConfirm
                    width: 96
                    height: 96
                    name: view.login.scannedName
                }
                BusyIndicator {
                    anchors.centerIn: parent
                    running: view.busy && view.byCode
                    palette.dark: Theme.accent
                }
                ActionButton {
                    objectName: "newCode"
                    anchors.centerIn: parent
                    visible: [LoginController.CodeEnded, LoginController.Failed, LoginController.Refused].includes(view.login.state)
                             || (view.login.state === LoginController.Limited && view.login.secondsLeft === 0)
                    kind: "main"
                    text: view.login.state === LoginController.CodeEnded ? "Lấy mã mới" : "Thử lại"
                    onClicked: view.login.startCode(view.renew)
                }
            }
            Text {
                objectName: "codeHint"
                anchors.horizontalCenter: parent.horizontalCenter
                width: 380
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: view.problem || (view.login.state === LoginController.WaitingConfirm ? "Bấm Đăng nhập trên điện thoại để tiếp tục"
                      : view.login.state === LoginController.CodeEnded ? "Mỗi mã chỉ dùng được trong vài phút" : view.login.codeChanged ? "Zalo vừa đổi mã. Hãy quét tiếp mã mới này" : "Mở Zalo trên điện thoại, chọn biểu tượng quét mã")
                textFormat: Text.PlainText
                color: view.problem ? Theme.error : view.login.codeChanged && code.visible ? Theme.warning : Theme.text
                font { pixelSize: 15; weight: view.login.codeChanged && code.visible ? Font.DemiBold : Font.Normal }
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                opacity: view.login.state === LoginController.WaitingScan ? 1 : 0
                text: "Mã hết hạn sau " + view.clock(view.login.secondsLeft)
                color: Theme.dim
                font.pixelSize: 13
            }
        }

        Column {
            objectName: "passwordPage"
            visible: !view.byCode
            anchors.centerIn: parent
            width: 340
            spacing: 8

            Text {
                text: "Đăng nhập bằng số điện thoại"
                color: Theme.text
                bottomPadding: 12
                font { pixelSize: 22; weight: Font.DemiBold }
            }
            Text { text: "Số điện thoại"; color: Theme.dim; font.pixelSize: 13 }
            TextInputField {
                id: phone
                objectName: "phone"
                width: parent.width
                enabled: !view.busy
                placeholderText: "0912 345 678"
                inputMethodHints: Qt.ImhDialableCharactersOnly
                Accessible.name: "Số điện thoại"
                onAccepted: password.forceActiveFocus()
            }
            Text { text: "Mật khẩu"; color: Theme.dim; topPadding: 6; font.pixelSize: 13 }
            TextInputField {
                id: password
                objectName: "password"
                width: parent.width
                rightPadding: 64
                enabled: !view.busy
                wrong: view.login.state === LoginController.Refused
                echoMode: reveal.checked ? TextInput.Normal : TextInput.Password
                inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                Accessible.name: "Mật khẩu"
                onAccepted: view.submit()

                ActionButton {
                    id: reveal
                    anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    kind: "link"
                    checkable: true
                    focusPolicy: Qt.NoFocus
                    text: checked ? "Ẩn" : "Hiện"
                }
            }
            Text {
                objectName: "passwordProblem"
                width: parent.width
                visible: text !== ""
                text: view.problem
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Theme.error
                font.pixelSize: 13
            }
            Item { width: 1; height: 6 }
            ActionButton {
                id: submitButton
                objectName: "submit"
                width: parent.width
                implicitHeight: 46
                kind: "main"
                enabled: !view.busy && phone.text.replace(/\D/g, "").length >= 9 && password.text !== ""
                         && !(view.login.state === LoginController.Limited && view.login.secondsLeft > 0)
                text: view.busy ? "Đang đăng nhập…" : "Đăng nhập"
                onClicked: view.submit()
            }
            Text {
                width: parent.width
                topPadding: 8
                text: "Mật khẩu chỉ gửi tới máy chủ Zalo và không được lưu lại. Zalo có thể yêu cầu xác minh thêm trên điện thoại."
                wrapMode: Text.Wrap
                lineHeight: 1.2
                color: Theme.dim
                font.pixelSize: 13
            }
        }
    }

    Rectangle {
        id: warning
        anchors { left: side.right; right: parent.right; bottom: parent.bottom; margins: 24 }
        height: warningText.implicitHeight + 28
        radius: 10
        color: Theme.warningBack

        Icon {
            x: 16
            anchors.verticalCenter: parent.verticalCenter
            name: "warning"
            color: Theme.warning
        }
        Text {
            id: warningText
            anchors { left: parent.left; leftMargin: 50; right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
            text: "Đây là ứng dụng không chính thức. Zalo có thể hạn chế tài khoản dùng ứng dụng bên thứ ba, và Zalo PC của tài khoản này sẽ bị đăng xuất."
                  + (view.keysInFile ? " Máy này không có kho khóa hệ thống, nên khóa được lưu trong một tệp chỉ bạn đọc được." : "")
            wrapMode: Text.Wrap
            lineHeight: 1.2
            color: Theme.text
            font.pixelSize: 13
        }
    }
}
