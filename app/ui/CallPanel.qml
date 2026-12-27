import QtQuick
import QtQuick.Controls.Basic

// Who calls or is called, how it goes, and what can be done about it.
Rectangle {
    id: panel

    required property CallController call
    readonly property bool asked: call.incoming && call.step === CallController.Ringing

    implicitWidth: 320
    implicitHeight: 380
    color: Theme.card

    component Round: AbstractButton {
        id: round
        property string drawing
        property color fill: Theme.field
        property color ink: Theme.text
        property bool turned
        // Cannot be used now. It still tells why, which a disabled button would not.
        property bool barred
        width: 60
        height: 60
        background: Rectangle {
            radius: 30
            color: round.fill
            opacity: round.barred ? 0.45 : round.down ? 0.75 : 1
            border { width: round.visualFocus ? 2 : 0; color: Theme.text }
        }
        ToolTip.visible: hovered
        ToolTip.delay: 600
        ToolTip.text: text
        HoverHandler { cursorShape: round.barred ? Qt.ForbiddenCursor : Qt.PointingHandCursor }
        Icon {
            anchors.centerIn: parent
            opacity: round.barred ? 0.45 : 1
            name: round.drawing
            size: 26
            color: round.ink
            // The receiver as it lies.
            rotation: round.turned ? 135 : 0
        }
    }

    Column {
        anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: 44; margins: 24 }
        spacing: 12

        Item {
            width: parent.width
            height: 110

            // Grows with the voice on this side, so that one sees that the microphone hears.
            Rectangle {
                anchors.centerIn: parent
                width: 96 + 34 * Math.min(1, panel.call.level * 2)
                height: width
                radius: width / 2
                visible: panel.call.step === CallController.Talking && !panel.call.muted
                color: Theme.accent
                opacity: 0.22
                Behavior on width { NumberAnimation { duration: 90 } }
            }
            Avatar {
                anchors.centerIn: parent
                width: 96
                height: 96
                name: panel.call.name || Theme.unnamed
                source: panel.call.avatar
            }
        }
        Text {
            objectName: "callName"
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: panel.call.name || Words.of(panel.call.discreet ? "call.someone" : "person.unnamed")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 20; weight: Font.DemiBold }
        }
        Text {
            objectName: "callStatus"
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: panel.call.status
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.dim
            font.pixelSize: 15
        }
        Text {
            objectName: "callWeak"
            width: parent.width
            visible: panel.call.weak
            horizontalAlignment: Text.AlignHCenter
            text: Words.of("call.weak")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.error
            font.pixelSize: 13
        }
    }
    Row {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 34 }
        spacing: 34
        visible: panel.call.busy

        Round {
            objectName: "callMute"
            visible: !panel.asked
            readonly property bool off: panel.call.muted && !panel.call.deaf
            barred: panel.call.deaf
            drawing: panel.call.muted || panel.call.deaf ? "microphoneOff" : "microphone"
            fill: off ? Theme.text : Theme.field
            ink: off ? Theme.card : Theme.text
            text: Words.of(panel.call.deaf ? "call.deaf" : panel.call.muted ? "call.unmute" : "call.mute")
            onClicked: if (!panel.call.deaf) panel.call.setMuted(!panel.call.muted)
        }
        Round {
            objectName: "callEnd"
            drawing: "call"
            turned: true
            fill: Theme.alert
            ink: "#ffffff"
            text: Words.of(panel.asked ? "call.decline" : "call.hangUp")
            onClicked: panel.call.hangUp()
        }
        Round {
            objectName: "callAccept"
            visible: panel.asked
            drawing: "call"
            fill: "#1f8a4c"
            ink: "#ffffff"
            text: Words.of("call.accept")
            onClicked: panel.call.accept()
        }
    }
}
