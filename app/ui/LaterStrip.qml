import QtQuick
import QtQuick.Controls.Basic

// Above the place to write: how many texts wait for their time. A click shows them.
Rectangle {
    id: strip

    required property LaterModel later
    readonly property int count: later.waiting.length

    height: count > 0 ? 34 : 0
    visible: count > 0
    color: hover.hovered ? Theme.hover : "transparent"

    Accessible.role: Accessible.Button
    Accessible.name: words.text
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        onPressedChanged: if (pressed) turn.press()
        onTapped: if (turn.opens()) all.active = true
    }
    Turn { id: turn; open: all.active }

    Icon {
        id: drawing
        x: 20
        anchors.verticalCenter: parent.verticalCenter
        name: "later"
        size: 18
        color: strip.later.missed > 0 ? Theme.error : Theme.accent
    }
    Text {
        id: words
        objectName: "laterCount"
        anchors { left: drawing.right; leftMargin: 10; right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
        text: strip.later.missed > 0 ? Words.of("later.missed", { count: strip.later.missed }) : Words.of("later.count", { count: strip.count })
        elide: Text.ElideRight
        color: strip.later.missed > 0 ? Theme.error : Theme.dim
        font.pixelSize: 13
    }

    Loader {
        id: all
        active: false
        sourceComponent: Popup {
            x: 12
            y: -height - 4
            width: strip.width - 24
            height: Math.min(contentHeight + 12, 320)
            padding: 6
            visible: true
            focus: true
            onClosed: all.active = false
            background: Rectangle {
                radius: 12
                color: Theme.card
                border { width: 1; color: Theme.line }
            }
            contentItem: ListView {
                implicitHeight: contentHeight
                clip: true
                model: strip.later.waiting
                boundsBehavior: Flickable.StopAtBounds

                delegate: Item {
                    id: entry
                    required property var modelData
                    width: ListView.view.width
                    height: 56

                    Column {
                        anchors { left: parent.left; leftMargin: 10; right: now.left; rightMargin: 10; verticalCenter: parent.verticalCenter }

                        Text {
                            width: parent.width
                            text: entry.modelData.text
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: Theme.text
                            font.pixelSize: 14
                        }
                        Text {
                            width: parent.width
                            text: entry.modelData.missed ? Words.of("later.wasFor", { time: entry.modelData.when }) : entry.modelData.when
                            elide: Text.ElideRight
                            color: entry.modelData.missed ? Theme.error : Theme.dim
                            font.pixelSize: 12
                        }
                    }
                    ActionButton {
                        id: now
                        objectName: "sendNow"
                        anchors { right: drop.left; rightMargin: 6; verticalCenter: parent.verticalCenter }
                        implicitHeight: 32
                        text: Words.of("later.now")
                        onClicked: strip.later.sendNow(entry.modelData.id)
                    }
                    SureButton {
                        id: drop
                        objectName: "dropLater"
                        anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
                        text: Words.of("later.drop")
                        onConfirmed: strip.later.remove(entry.modelData.id)
                    }
                }
            }
        }
    }
    onCountChanged: if (count === 0) all.active = false
}
