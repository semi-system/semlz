import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: rail

    required property AccountController accounts
    signal signOutChosen()

    implicitWidth: 64
    color: Theme.rail

    readonly property string statusText: {
        switch (accounts.status) {
        case AccountController.Online:
            return "Trực tuyến";
        case AccountController.Connecting:
            return "Đang kết nối…";
        case AccountController.Offline:
            return "Mất kết nối";
        case AccountController.Expired:
            return "Đã đăng xuất";
        default:
            return "Không mở được dữ liệu";
        }
    }

    AbstractButton {
        id: me
        objectName: "me"
        anchors.horizontalCenter: parent.horizontalCenter
        y: 13
        text: rail.accounts.name || Theme.unnamed
        contentItem: Avatar {
            implicitWidth: 38
            implicitHeight: 38
            name: me.text
        }
        background: Rectangle {
            radius: width / 2
            anchors { fill: parent; margins: -3 }
            color: "transparent"
            border { width: me.visualFocus || menu.visible ? 2 : 0; color: Theme.accent }
        }
        onClicked: menu.open()

        Popup {
            id: menu
            objectName: "accountMenu"
            x: rail.width - me.x
            width: 260
            padding: 16
            background: Rectangle {
                radius: 14
                color: Theme.card
                border { width: 1; color: Theme.line }
            }
            contentItem: Column {
                spacing: 4

                Text {
                    width: parent.width
                    text: me.text
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.text
                    font { pixelSize: 16; weight: Font.DemiBold }
                }
                Text {
                    text: rail.statusText
                    color: Theme.dim
                    bottomPadding: 10
                    font.pixelSize: 13
                }
                ActionButton {
                    objectName: "signOut"
                    width: parent.width
                    text: rail.accounts.status === AccountController.Expired ? "Xóa dữ liệu trên máy này…" : "Đăng xuất…"
                    onClicked: {
                        menu.close();
                        rail.signOutChosen();
                    }
                }
            }
        }
    }
    Rectangle {
        id: chats
        anchors.horizontalCenter: parent.horizontalCenter
        y: 72
        width: 46
        height: 46
        radius: 11
        color: Theme.selected

        Icon {
            anchors.centerIn: parent
            name: "chat"
            size: 24
            color: Theme.accent
        }
    }
    Badge {
        anchors { left: chats.right; leftMargin: -16; top: chats.top; topMargin: -3 }
        count: rail.accounts.unread
    }
}
