import QtQuick
import QtQuick.Controls.Basic

// Prepared texts whose word goes with what is being written after a stroke.
Rectangle {
    id: list

    required property QuickMessages quick
    // What stands after the stroke.
    property string wanted
    readonly property var found: {
        quick.all;
        return quick.matching(wanted);
    }
    property alias current: view.currentIndex
    signal chosen(var message)
    signal editChosen()

    objectName: "quickMessages"
    width: 380
    height: view.height + edit.height + 12
    radius: 12
    color: Theme.card
    border { width: 1; color: Theme.line }

    ListView {
        id: view
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 6 }
        height: Math.min(contentHeight, 240)
        clip: true
        model: list.found
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: SmoothBar {}

        delegate: Rectangle {
            id: row
            required property var modelData
            required property int index
            objectName: "quick " + modelData.keyword
            width: ListView.view.width
            height: 46
            radius: 8
            color: ListView.isCurrentItem || hover.hovered ? Theme.hover : "transparent"

            Text {
                anchors { left: parent.left; right: parent.right; margins: 10 }
                y: 5
                text: "/" + row.modelData.keyword
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.accent
                font { pixelSize: 13; weight: Font.DemiBold }
            }
            Text {
                anchors { left: parent.left; right: parent.right; margins: 10 }
                y: 24
                text: row.modelData.text.replace(/\s+/g, " ")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font.pixelSize: 13
            }
            HoverHandler { id: hover }
            TapHandler { onTapped: list.chosen(row.modelData) }
        }
    }
    AbstractButton {
        id: edit
        objectName: "editQuick"
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 6 }
        height: 34
        focusPolicy: Qt.NoFocus
        text: Words.of("quick.edit")
        onClicked: list.editChosen()
        background: Rectangle {
            radius: 8
            color: edit.hovered ? Theme.hover : "transparent"
        }
        contentItem: Text {
            leftPadding: 4
            verticalAlignment: Text.AlignVCenter
            text: edit.text
            color: Theme.dim
            font.pixelSize: 13
        }
    }
}
