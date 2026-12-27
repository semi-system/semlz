import QtQuick

// Changes how the selected letters look, or those that are written next.
Row {
    id: bar

    required property Formatter formatter

    spacing: 2

    component Choice: IconButton {
        property bool taken
        // Clicking leaves the keyboard with the text.
        focusPolicy: Qt.TabFocus
        ink: taken ? Theme.accent : Theme.dim
    }
    component Letter: Choice {
        id: letter
        property alias letterFont: glyph.font
        property string glyphText
        Text {
            id: glyph
            anchors.centerIn: parent
            text: letter.glyphText
            color: letter.ink
            font.pixelSize: 16
        }
    }

    Letter {
        objectName: "bold"
        glyphText: "B"
        letterFont.weight: Font.Bold
        text: Words.of("format.bold")
        taken: bar.formatter.bold
        onClicked: bar.formatter.toggle(Formatter.Bold)
    }
    Letter {
        objectName: "italic"
        glyphText: "I"
        letterFont.italic: true
        text: Words.of("format.italic")
        taken: bar.formatter.italic
        onClicked: bar.formatter.toggle(Formatter.Italic)
    }
    Letter {
        objectName: "underline"
        glyphText: "U"
        letterFont.underline: true
        text: Words.of("format.underline")
        taken: bar.formatter.underline
        onClicked: bar.formatter.toggle(Formatter.Underline)
    }
    Letter {
        objectName: "strike"
        glyphText: "S"
        letterFont.strikeout: true
        text: Words.of("format.strike")
        taken: bar.formatter.strike
        onClicked: bar.formatter.toggle(Formatter.Strike)
    }
    Letter {
        objectName: "large"
        glyphText: "A"
        letterFont.pixelSize: 20
        text: Words.of("format.large")
        taken: bar.formatter.size > 0
        onClicked: bar.formatter.setSize(1)
    }
    Letter {
        objectName: "small"
        glyphText: "A"
        letterFont.pixelSize: 12
        text: Words.of("format.small")
        taken: bar.formatter.size < 0
        onClicked: bar.formatter.setSize(-1)
    }
    Repeater {
        model: bar.formatter.colors

        Choice {
            id: paint
            required property string modelData
            objectName: "paint " + modelData
            text: Words.of("format.color")
            taken: bar.formatter.color === modelData
            onClicked: bar.formatter.setColor(modelData)
            Rectangle {
                anchors.centerIn: parent
                width: 16
                height: 16
                radius: 8
                color: paint.modelData
                border { width: paint.taken ? 2 : 0; color: Theme.text }
            }
        }
    }
}
