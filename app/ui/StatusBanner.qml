import QtQuick

// Says why nothing arrives. Short interruptions are not worth a word.
Rectangle {
    id: banner

    required property AccountController accounts
    signal loginChosen()
    signal retryChosen()

    readonly property int status: accounts.status
    readonly property bool ended: status === AccountController.Expired || status === AccountController.Unavailable
    property bool late
    property bool wasOnline
    readonly property string text: {
        if (status === AccountController.Expired)
            return "Phiên đăng nhập đã hết hạn. Đăng nhập lại để tiếp tục, lịch sử vẫn được giữ.";
        if (status === AccountController.Unavailable)
            return "Không mở được dữ liệu của tài khoản này, có thể vì kho khóa của hệ thống đang khóa. Các tệp vẫn còn nguyên.";
        if (status === AccountController.Online || !late)
            return "";
        return wasOnline || status === AccountController.Offline ? "Mất kết nối. Đang thử lại…" : "Đang kết nối…";
    }

    objectName: "banner"
    visible: text !== ""
    height: visible ? Math.max(36, label.implicitHeight + 18, action.visible ? 56 : 0) : 0
    color: Theme.warningBack

    onStatusChanged: {
        if (status === AccountController.Online) {
            wasOnline = true;
            late = false;
        }
    }
    Timer {
        interval: 1500
        running: banner.status !== AccountController.Online && !banner.ended && !banner.late
        onTriggered: banner.late = true
    }

    Text {
        id: label
        anchors {
            left: parent.left
            leftMargin: 20
            right: action.visible ? action.left : parent.right
            rightMargin: 20
            verticalCenter: parent.verticalCenter
        }
        horizontalAlignment: action.visible ? Text.AlignLeft : Text.AlignHCenter
        text: banner.text
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: action.visible ? Theme.text : Theme.warning
        font.pixelSize: action.visible ? 14 : 13
    }
    ActionButton {
        id: action
        objectName: banner.status === AccountController.Expired ? "loginAgain" : "tryAgain"
        visible: banner.ended
        anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
        kind: "main"
        text: banner.status === AccountController.Expired ? "Đăng nhập lại" : "Thử lại"
        onClicked: banner.status === AccountController.Expired ? banner.loginChosen() : banner.retryChosen()
    }
}
