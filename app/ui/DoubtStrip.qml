import QtQuick

// Below the name of an encrypted conversation, while the keys of the other person are not what they were.
Rectangle {
    id: strip

    required property MessageModel messages
    required property string name
    signal compareChosen()

    objectName: "doubtStrip"
    visible: messages.doubted
    height: visible ? words.height + 24 : 0
    color: Theme.warningBack

    Text {
        id: words
        anchors { left: parent.left; leftMargin: 20; right: compare.left; rightMargin: 14; verticalCenter: parent.verticalCenter }
        text: Words.of("encryption.doubt", { name: strip.name })
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Theme.text
        font.pixelSize: 13
    }
    ActionButton {
        id: compare
        objectName: "compareCode"
        anchors { right: fine.left; rightMargin: 6; verticalCenter: parent.verticalCenter }
        implicitHeight: 32
        text: Words.of("encryption.compare")
        onClicked: strip.compareChosen()
    }
    ActionButton {
        id: fine
        objectName: "trustKeys"
        anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
        implicitHeight: 32
        kind: "link"
        text: Words.of("encryption.fine")
        onClicked: strip.messages.trust()
    }
}
