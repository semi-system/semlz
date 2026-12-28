import QtQuick
import QtQuick.Controls.Basic

// The first pinned message below the name of the conversation. A click goes to it, and beside it is a list of all.
Rectangle {
    id: strip

    required property PinModel pins
    readonly property var first: pins.pins[0]
    readonly property int count: pins.pins.length

    height: first ? 48 : 0
    visible: first !== undefined
    color: hover.hovered ? Theme.hover : Theme.card

    Accessible.role: Accessible.Button
    Accessible.name: Words.of("pin.named", { text: first?.text ?? "" })
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: strip.pins.open(0) }

    Icon {
        id: drawing
        x: 20
        anchors.verticalCenter: parent.verticalCenter
        name: "pin"
        color: Theme.accent
    }
    Column {
        anchors { left: drawing.right; leftMargin: 14; right: more.left; rightMargin: 12; verticalCenter: parent.verticalCenter }

        Text {
            objectName: "firstPin"
            width: parent.width
            text: strip.first?.text ?? ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.text
            font { pixelSize: 14; weight: Font.DemiBold }
        }
        Text {
            width: parent.width
            text: strip.first?.name || Words.of(strip.first?.what === "note" ? "pin.note" : strip.first?.what === "poll" ? "pin.poll" : "pin.pinned")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 12
        }
    }
    AbstractButton {
        id: more
        objectName: "allPins"
        anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
        implicitWidth: label.implicitWidth + 20
        implicitHeight: 30
        text: Words.of("pin.all")
        onPressed: turn.press()
        onClicked: if (turn.opens()) all.active = true
        Turn { id: turn; open: all.active }
        Accessible.name: text
        background: Rectangle {
            radius: 15
            color: more.hovered ? Theme.selected : "transparent"
            border { width: more.visualFocus ? 2 : 0; color: Theme.accent }
        }
        contentItem: Text {
            id: label
            text: Words.of("pin.count", { count: strip.count })
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            color: Theme.accent
            font.pixelSize: 13
        }
    }
    Rectangle {
        anchors.bottom: parent.bottom
        width: parent.width
        height: 1
        color: Theme.line
    }

    Loader {
        id: all
        active: false
        sourceComponent: Popup {
            x: 12
            y: strip.height + 6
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
                model: strip.pins.pins
                boundsBehavior: Flickable.StopAtBounds

                delegate: AbstractButton {
                    id: entry
                    required property int index
                    required property var modelData

                    objectName: "pin " + index
                    width: ListView.view.width
                    height: 54
                    text: modelData.text
                    onClicked: {
                        strip.pins.open(index);
                        all.active = false;
                    }
                    background: Rectangle {
                        radius: 8
                        color: entry.hovered ? Theme.hover : "transparent"
                        border { width: entry.visualFocus ? 2 : 0; color: Theme.accent }
                    }
                    contentItem: Item {
                        Column {
                            anchors { left: parent.left; leftMargin: 10; right: release.left; rightMargin: 10; verticalCenter: parent.verticalCenter }

                            Text {
                                width: parent.width
                                text: entry.text
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: Theme.text
                                font.pixelSize: 14
                            }
                            Text {
                                width: parent.width
                                visible: text !== ""
                                text: entry.modelData.name
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: Theme.dim
                                font.pixelSize: 12
                            }
                        }
                        SureButton {
                            id: release
                            objectName: "releasePin"
                            anchors { right: parent.right; rightMargin: 2; verticalCenter: parent.verticalCenter }
                            enabled: !strip.pins.busy
                            drawing: "close"
                            text: Words.of("pin.release")
                            sureText: Words.of("pin.releaseSure")
                            onConfirmed: strip.pins.release(entry.modelData.id)
                        }
                    }
                }
            }
        }
    }
    // Nothing left to list.
    onFirstChanged: if (!first) all.active = false
}
