import QtQuick

// What can be drawn onto a part of the screen, and in which colour.
Rectangle {
    id: tools

    required property ShotMarks marks

    width: row.width + 12
    height: 40
    radius: 9
    color: Theme.card

    Row {
        id: row
        x: 6
        height: parent.height
        spacing: 2

        Repeater {
            model: [
                { name: "pen", icon: "pencil", tool: ShotMarks.Pen },
                { name: "frame", icon: "frame", tool: ShotMarks.Frame },
                { name: "arrow", icon: "arrow", tool: ShotMarks.Arrow },
                { name: "cover", icon: "mosaic", tool: ShotMarks.Cover },
                { name: "write", icon: "letters", tool: ShotMarks.Text }
            ]

            IconButton {
                required property var modelData
                readonly property bool chosen: tools.marks.tool === modelData.tool

                objectName: "mark " + modelData.name
                anchors.verticalCenter: parent.verticalCenter
                drawing: modelData.icon
                drawingSize: 18
                ink: chosen ? Theme.accent : Theme.dim
                text: Words.of("screen." + modelData.name)
                focusPolicy: Qt.NoFocus
                // Once more gives the mouse back to choosing the part.
                onClicked: tools.marks.tool = chosen ? ShotMarks.None : modelData.tool
            }
        }
        Repeater {
            model: ["#e03131", "#f08c00", "#2f9e44", "#1c7ed6", "#212529"]

            Item {
                id: dot
                required property string modelData
                readonly property bool chosen: Qt.colorEqual(tools.marks.color, modelData)

                objectName: "color " + modelData
                width: 24
                height: parent.height

                Rectangle {
                    anchors.centerIn: parent
                    width: 16
                    height: 16
                    radius: 8
                    color: dot.modelData
                    border { width: 1; color: Theme.line }
                }
                Rectangle {
                    visible: dot.chosen
                    anchors.centerIn: parent
                    width: 22
                    height: 22
                    radius: 11
                    color: "transparent"
                    border { width: 1.5; color: Theme.accent }
                }
                TapHandler { onTapped: tools.marks.color = dot.modelData }
            }
        }
        IconButton {
            objectName: "undoMark"
            anchors.verticalCenter: parent.verticalCenter
            enabled: tools.marks.count > 0
            drawing: "undo"
            drawingSize: 18
            text: Words.of("screen.undo")
            focusPolicy: Qt.NoFocus
            onClicked: tools.marks.undo()
        }
    }
}
