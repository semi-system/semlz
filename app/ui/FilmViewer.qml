import QtQuick
import QtQuick.Controls.Basic

// A film over the whole window.
Popup {
    id: viewer

    required property MessageModel messages
    required property string url
    required property var localId
    signal saveChosen()

    objectName: "filmViewer"
    parent: Overlay.overlay
    width: parent?.width ?? 0
    height: parent?.height ?? 0
    padding: 0
    modal: true
    focus: true
    background: Rectangle { color: "#f2101214" }

    contentItem: Item {
        id: hall
        focus: true
        Keys.onSpacePressed: film.toggle()
        Keys.onLeftPressed: film.skip(-5)
        Keys.onRightPressed: film.skip(5)

        // Here and below, only for itself. Otherwise what lies under the popup is clicked as well.
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: viewer.close() }
        Item {
            id: screen
            readonly property real room: Math.min(1, (hall.width - 80) * Screen.devicePixelRatio / Math.max(1, film.size.width),
                                                  (hall.height - 200) * Screen.devicePixelRatio / Math.max(1, film.size.height))
            anchors.centerIn: parent
            width: film.size.width / Screen.devicePixelRatio * room
            height: film.size.height / Screen.devicePixelRatio * room

            FilmView {
                id: film
                readonly property bool sideways: degrees % 180 !== 0
                objectName: "film"
                messages: viewer.messages
                url: viewer.url
                anchors.centerIn: parent
                width: sideways ? parent.height : parent.width
                height: sideways ? parent.width : parent.height
                rotation: degrees
            }
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: film.toggle() }
        }
        Column {
            anchors.centerIn: parent
            visible: film.loading || film.failed || patience.over
            spacing: 14

            // The next picture is often there a moment later.
            Timer {
                id: patience
                property bool over
                interval: 500
                running: film.waiting
                onRunningChanged: if (!running) over = false
                onTriggered: over = true
            }

            Text {
                objectName: "filmStatus"
                anchors.horizontalCenter: parent.horizontalCenter
                text: film.failed ? Words.of("film.failed") : film.progress > 0 ? Words.of("film.loading", { percent: Math.round(film.progress * 100) }) : Words.of("app.loading")
                color: "#ffffff"
                font.pixelSize: 15
            }
            ActionButton {
                objectName: "saveInstead"
                anchors.horizontalCenter: parent.horizontalCenter
                visible: film.failed
                kind: "main"
                text: Words.of("film.save")
                onClicked: viewer.saveChosen()
            }
        }
        OverlayButton {
            objectName: "saveFilm"
            anchors { right: close.left; rightMargin: 10; top: parent.top; topMargin: 16 }
            drawing: "save"
            text: Words.of("film.save")
            onClicked: viewer.saveChosen()
        }
        OverlayButton {
            id: close
            objectName: "closeFilm"
            anchors { right: parent.right; top: parent.top; margins: 16 }
            drawing: "close"
            text: Words.of("app.close")
            onClicked: viewer.close()
        }
        Row {
            anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 24 }
            visible: !film.loading && !film.failed
            spacing: 14

            OverlayButton {
                objectName: "playFilm"
                drawing: film.playing ? "pause" : "play"
                text: Words.of(film.playing ? "voice.pause" : "film.play")
                onClicked: film.toggle()
            }
            Text {
                height: 44
                verticalAlignment: Text.AlignVCenter
                text: film.time
                color: "#ffffff"
                font { pixelSize: 14; features: { "tnum": 1 } }
            }
            Slider {
                id: bar
                objectName: "filmPlace"
                width: Math.max(120, Math.min(520, hall.width - 320))
                height: 44
                focusPolicy: Qt.NoFocus
                Accessible.name: Words.of("film.place")
                value: film.place
                onMoved: film.seek(value)
                // Moving it breaks the binding.
                onPressedChanged: if (!pressed) value = Qt.binding(() => film.place)
                background: Rectangle {
                    y: (parent.height - height) / 2
                    width: parent.width
                    height: 4
                    radius: 2
                    color: "#4dffffff"

                    Rectangle {
                        width: bar.visualPosition * parent.width
                        height: 4
                        radius: 2
                        color: "#ffffff"
                    }
                }
                handle: Rectangle {
                    x: bar.visualPosition * (bar.width - width)
                    y: (bar.height - height) / 2
                    width: 14
                    height: 14
                    radius: 7
                    color: "#ffffff"
                }
            }
            Text {
                height: 44
                verticalAlignment: Text.AlignVCenter
                text: film.length
                color: "#ffffff"
                font { pixelSize: 14; features: { "tnum": 1 } }
            }
        }
    }
}
