import QtQuick
import QtQuick.Controls.Basic

// A voice message: play it, move in it, or read it.
Item {
    id: card

    required property VoicePlayer voices
    required property var localId
    required property string url
    property string length
    // What was said, or empty as long as nobody asked.
    property string words
    // Whether the service can be asked.
    property bool ready
    property real room
    readonly property bool current: voices.current === url
    readonly property bool busy: { voices.revision; return voices.isBeingRead(localId); }
    readonly property var peaks: { voices.revision; return voices.peaksOf(url); }
    readonly property int bars: 32

    implicitWidth: Math.min(room, Math.max(280, wordsText.visible ? wordsText.implicitWidth : 0))
    implicitHeight: 48 + (wordsText.visible ? wordsText.height + 10 : 0)

    AbstractButton {
        id: play
        objectName: "playVoice"
        width: 44
        height: 44
        text: card.current && card.voices.playing ? Words.of("voice.pause") : Words.of("voice.play")
        onClicked: card.voices.toggle(card.url)
        background: Rectangle {
            radius: 22
            color: Theme.accent
            border { width: play.visualFocus ? 2 : 0; color: Theme.text }
        }
        Icon {
            anchors.centerIn: parent
            visible: !spinner.running
            name: card.current && card.voices.playing ? "pause" : "play"
            color: Theme.accentText
        }
        BusyIndicator {
            id: spinner
            anchors.centerIn: parent
            width: 30
            height: 30
            running: card.current && card.voices.loading
            palette.dark: Theme.accentText
        }
        HoverHandler { cursorShape: Qt.PointingHandCursor }
    }
    Item {
        id: wave
        anchors { left: play.right; leftMargin: 12; right: read.left; rightMargin: 10 }
        height: 28

        Row {
            anchors.verticalCenter: parent.verticalCenter
            spacing: (wave.width - card.bars * 3) / (card.bars - 1)

            Repeater {
                model: card.bars

                Rectangle {
                    required property int index
                    readonly property bool heard: card.current && index < card.voices.place * card.bars

                    anchors.verticalCenter: parent.verticalCenter
                    width: 3
                    radius: 1.5
                    // Even until it was played for the first time.
                    height: 4 + 22 * (card.peaks[index] ?? 0.15)
                    color: heard ? Theme.accent : Theme.dim
                    opacity: heard ? 1 : 0.6
                }
            }
        }
        TapHandler {
            enabled: card.current
            onTapped: point => card.voices.seek(point.position.x / wave.width)
        }
        DragHandler {
            enabled: card.current
            target: null
            xAxis.enabled: true
            yAxis.enabled: false
            onCentroidChanged: if (active) card.voices.seek(centroid.position.x / wave.width)
        }
    }
    Text {
        anchors { left: wave.left; top: wave.bottom }
        text: card.current && (card.voices.playing || card.voices.place > 0) ? card.voices.time + " / " + card.length : card.length
        color: Theme.dim
        font.pixelSize: 12
    }
    AbstractButton {
        id: read
        objectName: "readVoice"
        anchors { right: parent.right; verticalCenter: play.verticalCenter }
        visible: card.words === ""
        width: visible ? 34 : 0
        height: 34
        enabled: card.ready && !card.busy
        opacity: enabled || card.busy ? 1 : 0.4
        text: Words.of("voice.toText")
        onClicked: card.voices.read(card.localId)
        background: Rectangle {
            radius: 9
            color: read.hovered || read.visualFocus ? Theme.hover : Theme.card
            opacity: 0.8
        }
        ToolTip.visible: hovered
        ToolTip.delay: 600
        ToolTip.text: Words.of("voice.toTextHint")
        Text {
            anchors.centerIn: parent
            visible: !card.busy
            text: "A"
            color: Theme.dim
            font { pixelSize: 16; weight: Font.DemiBold }
        }
        BusyIndicator {
            anchors.centerIn: parent
            width: 26
            height: 26
            running: card.busy
            palette.dark: Theme.dim
        }
    }
    Text {
        id: wordsText
        objectName: "voiceWords"
        visible: text !== ""
        y: 56
        width: card.width > 0 ? card.width : card.room
        text: card.words
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: Theme.text
        font.pixelSize: Preferences.textSize
    }
}
