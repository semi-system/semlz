import QtQuick
import QtQuick.Controls.Basic

// Asks everyone in the group a question.
Question {
    id: dialog

    required property Board board
    property var texts: []
    readonly property var answers: texts.map(text => (text ?? "").trim()).filter(text => text)
    readonly property bool doubled: new Set(answers).size < answers.length
    readonly property bool ready: question.text.trim() !== "" && answers.length > 1 && !doubled && !board.busy
    readonly property var ends: [0, 1, 3, 7]
    property int days: 0

    function submit() {
        if (ready)
            board.createPoll(question.text.trim(), answers, several.checked, extendable.checked, anonymous.checked, hidden.checked,
                             days ? Date.now() + days * 24 * 3600 * 1000 : 0);
    }

    objectName: "pollDialog"
    title: Words.of("poll.create")
    onOpened: question.forceActiveFocus()

    Connections {
        target: dialog.board
        function onDone() { dialog.close(); }
    }

    Column {
        width: parent.width
        spacing: 12

        TextInputField {
            id: question
            objectName: "pollQuestion"
            width: parent.width
            maximumLength: 200
            placeholderText: Words.of("poll.question")
            Accessible.name: placeholderText
        }
        Flickable {
            width: parent.width
            height: Math.min(contentHeight, 212)
            contentHeight: lines.height
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: SmoothBar {}
            onContentHeightChanged: contentY = Math.max(0, contentHeight - height)

            Column {
                id: lines
                width: parent.width
                spacing: 8
                Repeater {
                    // Two at least, and always an empty one at the end for the next. Fields that are there
                    // stay the same when another one is added.
                    model: ListModel {
                        id: fields
                        ListElement { written: false }
                        ListElement { written: false }
                        ListElement { written: false }
                    }
                    TextInputField {
                        required property int index
                        objectName: "pollAnswer " + index
                        width: lines.width
                        implicitHeight: 40
                        maximumLength: 200
                        placeholderText: Words.of("poll.answer", { number: index + 1 })
                        Accessible.name: placeholderText
                        onTextEdited: {
                            const next = dialog.texts.slice();
                            next[index] = text;
                            dialog.texts = next;
                            if (index === fields.count - 1 && text !== "" && index < 29)
                                fields.append({ written: false });
                        }
                    }
                }
            }
        }
        Text {
            visible: dialog.doubled
            text: Words.of("poll.doubled")
            color: Theme.error
            font.pixelSize: 13
        }
        TickBox {
            id: several
            objectName: "pollSeveral"
            text: Words.of("poll.allowSeveral")
        }
        TickBox {
            id: extendable
            text: Words.of("poll.allowMore")
        }
        TickBox {
            id: anonymous
            text: Words.of("poll.hideNames")
        }
        TickBox {
            id: hidden
            text: Words.of("poll.hideResult")
        }
        Segmented {
            options: [{ value: 0, text: Words.of("poll.ends.never") }, { value: 1, text: Words.of("poll.ends.day") }, { value: 3, text: Words.of("poll.ends.threeDays") }, { value: 7, text: Words.of("poll.ends.week") }]
            value: dialog.days
            onChosen: value => dialog.days = value
        }
    }
    buttons: [
        ActionButton {
            text: Words.of("app.cancel")
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "createPoll"
            kind: "main"
            text: Words.of("poll.confirm")
            enabled: dialog.ready
            onClicked: dialog.submit()
        }
    ]
}
