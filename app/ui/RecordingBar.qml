import QtQuick

// Stands in place of the text field while a voice message is recorded.
Rectangle {
    id: bar

    required property VoiceRecorder recorder
    readonly property var levels: recorder.levels

    objectName: "recording"
    radius: 22
    color: Theme.field
    focus: true
    Keys.onEscapePressed: recorder.cancel()
    Keys.onReturnPressed: recorder.send()
    Keys.onEnterPressed: recorder.send()

    IconButton {
        id: drop
        objectName: "dropRecording"
        anchors { left: parent.left; leftMargin: 5; verticalCenter: parent.verticalCenter }
        drawing: "trash"
        text: Words.of("voice.drop")
        onClicked: bar.recorder.cancel()
    }
    Rectangle {
        id: light
        anchors { left: drop.right; leftMargin: 8; verticalCenter: parent.verticalCenter }
        width: 10
        height: 10
        radius: 5
        color: bar.recorder.full ? Theme.dim : Theme.alert
    }
    Text {
        id: time
        objectName: "recordingTime"
        anchors { left: light.right; leftMargin: 8; verticalCenter: parent.verticalCenter }
        width: 44
        text: bar.recorder.time
        color: Theme.text
        font { pixelSize: 14; features: { "tnum": 1 } }
    }
    Row {
        anchors { left: time.right; leftMargin: 8; right: hint.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
        height: 28
        spacing: 3
        clip: true
        layoutDirection: Qt.RightToLeft

        Repeater {
            model: bar.levels.length

            Rectangle {
                required property int index
                readonly property real level: bar.levels[bar.levels.length - 1 - index] ?? 0
                anchors.verticalCenter: parent.verticalCenter
                width: 3
                height: 3 + level * 23
                radius: 1.5
                color: Theme.accent
            }
        }
    }
    Text {
        id: hint
        anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
        text: Words.of(bar.recorder.full ? "voice.full" : "voice.recording")
        textFormat: Text.PlainText
        color: Theme.dim
        font.pixelSize: 13
    }
}
