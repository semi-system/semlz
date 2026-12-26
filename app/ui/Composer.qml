import QtQuick
import QtQuick.Controls.Basic

Item {
    id: composer

    // Which conversation the text belongs to. Every one keeps its own unfinished text.
    property string conversation
    property bool ready: true
    property string placeholder
    signal submitted(string text)

    property var drafts: ({})
    property string shown

    implicitHeight: Math.max(44, Math.min(160, input.implicitHeight)) + 24

    onConversationChanged: {
        drafts[shown] = input.text;
        shown = conversation;
        input.text = drafts[shown] ?? "";
        input.cursorPosition = input.length;
        focusInput();
    }
    onReadyChanged: focusInput()

    function focusInput() {
        if (ready && conversation !== "")
            input.forceActiveFocus();
    }
    function submit() {
        if (!ready || input.text.trim() === "")
            return;
        const text = input.text;
        input.clear();
        submitted(text);
    }
    // Unless something new has been typed already.
    function giveBack(text) {
        if (input.text === "")
            input.text = text;
    }

    Rectangle {
        anchors { left: parent.left; right: sendButton.left; verticalCenter: parent.verticalCenter; leftMargin: 16; rightMargin: 10 }
        height: parent.height - 24
        radius: 22
        color: Theme.field

        ScrollView {
            anchors { fill: parent; leftMargin: 8; rightMargin: 8 }

            TextArea {
                id: input
                objectName: "input"
                enabled: composer.ready
                placeholderText: composer.placeholder
                placeholderTextColor: Theme.dim
                textFormat: TextEdit.PlainText
                wrapMode: TextArea.Wrap
                color: Theme.text
                selectionColor: Theme.accent
                selectedTextColor: Theme.accentText
                font.pixelSize: 15
                topPadding: 12
                bottomPadding: 12
                background: null
                Keys.onPressed: event => {
                    if ((event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter) || event.modifiers & Qt.ShiftModifier)
                        return;
                    event.accepted = true;
                    // While an input method is composing, Enter belongs to the word.
                    if (inputMethodComposing)
                        Qt.inputMethod.commit();
                    else
                        composer.submit();
                }
            }
        }
    }
    AbstractButton {
        id: sendButton
        objectName: "send"
        anchors { right: parent.right; rightMargin: 16; bottom: parent.bottom; bottomMargin: 12 }
        width: 44
        height: 44
        text: "Gửi"
        focusPolicy: Qt.TabFocus
        enabled: composer.ready && input.text.trim() !== ""
        onClicked: composer.submit()
        background: Rectangle {
            radius: 22
            color: sendButton.enabled ? Theme.accent : Theme.field
            opacity: sendButton.down ? 0.75 : 1
            border { width: sendButton.visualFocus ? 2 : 0; color: Theme.text }
        }
        Icon {
            anchors.centerIn: parent
            name: "send"
            color: sendButton.enabled ? Theme.accentText : Theme.dim
        }
    }
}
