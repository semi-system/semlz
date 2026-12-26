import QtQuick

// Grey shapes in place of rows that are still on their way. Quick answers never show it.
Item {
    id: skeleton

    property bool waiting
    // Shapes of messages instead of conversations.
    property bool messages
    property bool shown

    onWaitingChanged: if (!waiting) shown = false
    Timer {
        interval: 150
        running: skeleton.waiting && !skeleton.shown
        onTriggered: skeleton.shown = true
    }

    Loader {
        anchors.fill: parent
        active: skeleton.shown
        sourceComponent: skeleton.messages ? bubbles : rows
    }

    component Pulse: Column {
        // Runs on the render thread and only while someone is waiting.
        OpacityAnimator on opacity {
            from: 1
            to: 0.45
            duration: 900
            easing.type: Easing.InOutSine
            loops: Animation.Infinite
        }
    }
    component Bar: Rectangle {
        height: 12
        radius: 6
        color: Theme.field
    }

    Component {
        id: rows
        Pulse {
            objectName: "conversationSkeleton"
            spacing: 2

            Repeater {
                model: 6
                Item {
                    id: row
                    required property int index
                    width: skeleton.width
                    height: 68

                    Rectangle {
                        x: 18
                        y: 12
                        width: 44
                        height: 44
                        radius: 22
                        color: Theme.field
                    }
                    Bar { x: 74; y: 17; width: 90 + row.index * 37 % 60 }
                    Bar { x: 74; y: 39; width: 130 + row.index * 53 % 80 }
                }
            }
        }
    }
    Component {
        id: bubbles
        Pulse {
            objectName: "messageSkeleton"
            anchors.bottom: parent?.bottom
            spacing: 14

            Repeater {
                model: [{ width: 260, own: false }, { width: 180, own: false }, { width: 230, own: true }, { width: 320, own: false }, { width: 150, own: true }]
                Item {
                    id: line
                    required property var modelData
                    width: skeleton.width
                    height: 40

                    Rectangle {
                        x: line.modelData.own ? parent.width - width - 20 : 62
                        width: Math.min(line.modelData.width, parent.width - 90)
                        height: 40
                        radius: 16
                        color: Theme.field
                    }
                }
            }
        }
    }
}
