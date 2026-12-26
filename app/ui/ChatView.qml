import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: view

    required property ConversationModel conversations
    required property MessageModel messages
    readonly property string title: conversations.titleOf(messages.conversationKey) || Theme.unnamed

    color: Theme.window

    Rectangle {
        id: sidebar
        width: Math.min(320, parent.width * 0.4)
        height: parent.height
        color: Theme.sidebar

        ConversationList {
            anchors.fill: parent
            model: view.conversations
            currentKey: view.messages.conversationKey
            onChosen: key => view.messages.conversationKey = key
        }
    }

    Rectangle {
        id: divider
        anchors.left: sidebar.right
        width: 1
        height: parent.height
        color: Theme.line
    }

    Item {
        anchors { left: divider.right; right: parent.right; top: parent.top; bottom: parent.bottom }

        Text {
            anchors.centerIn: parent
            visible: !chat.visible
            text: "Chọn một cuộc trò chuyện để bắt đầu"
            textFormat: Text.PlainText
            color: Theme.dim
            font.pixelSize: 15
        }

        Item {
            id: chat
            anchors.fill: parent
            visible: view.messages.conversationKey !== ""

            Text {
                id: header
                height: 56
                anchors { left: parent.left; right: parent.right; leftMargin: 16; rightMargin: 16 }
                verticalAlignment: Text.AlignVCenter
                text: view.title
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font { pixelSize: 17; weight: Font.DemiBold }
            }
            Rectangle {
                id: headerLine
                anchors.top: header.bottom
                width: parent.width
                height: 1
                color: Theme.line
            }
            MessageList {
                anchors { left: parent.left; right: parent.right; top: headerLine.bottom; bottom: composer.top; topMargin: 8; bottomMargin: 8 }
                model: view.messages
            }
            Rectangle {
                id: composer
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 12 }
                height: Math.min(160, input.implicitHeight)
                radius: 10
                color: Theme.incoming

                ScrollView {
                    anchors.fill: parent

                    TextArea {
                        id: input
                        placeholderText: "Nhập tin nhắn"
                        placeholderTextColor: Theme.dim
                        textFormat: TextEdit.PlainText
                        wrapMode: TextArea.Wrap
                        color: Theme.text
                        font.pixelSize: 15
                        padding: 11
                        background: null
                    }
                }
            }
        }
    }
}
