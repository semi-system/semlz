import QtQuick
import QtQuick.Controls.Basic

// Moving pictures to choose from. They move when pointed at.
Item {
    id: page

    required property MessageModel messages
    signal sent()

    GifPicker {
        id: picker
        messages: page.messages
    }
    TextInputField {
        id: search
        objectName: "gifSearch"
        anchors { left: parent.left; right: parent.right; leftMargin: 14; rightMargin: 14 }
        implicitHeight: 36
        placeholderText: Words.of("gifs.search")
        Accessible.name: placeholderText
        onTextEdited: later.restart()

        // Not at every letter.
        Timer {
            id: later
            interval: 450
            onTriggered: picker.search(search.text)
        }
    }
    GridView {
        id: grid
        objectName: "gifs"
        anchors { left: parent.left; right: parent.right; leftMargin: 11; rightMargin: 5; top: search.bottom; topMargin: 8; bottom: parent.bottom; bottomMargin: 8 }
        clip: true
        cellWidth: Math.floor((width - 6) / 2)
        cellHeight: Math.round(cellWidth * 0.72)
        boundsBehavior: Flickable.StopAtBounds
        // A number, so that more of them do not make the view begin again.
        model: picker.gifs.length
        // At least one more screenful is there before the end is reached.
        function fill() {
            if (contentHeight - contentY - height < height)
                picker.showMore();
        }
        onContentYChanged: fill()
        onContentHeightChanged: Qt.callLater(fill)
        ScrollBar.vertical: ScrollBar {}

        delegate: AbstractButton {
            id: cell
            required property int index
            readonly property var gif: picker.gifs[index] ?? ({ source: "", url: "", shape: 1 })
            objectName: "gif " + index
            width: GridView.view.cellWidth
            height: GridView.view.cellHeight
            text: Words.of("gifs.send")
            onClicked: {
                picker.send(index);
                page.sent();
            }

            background: Item {}
            contentItem: Item {
                Rectangle {
                    id: frame
                    anchors { fill: parent; margins: 3 }
                    radius: 8
                    color: Theme.field
                    clip: true
                    border { width: cell.visualFocus ? 2 : 0; color: Theme.accent }

                    Image {
                        id: still
                        // Covers the frame, whatever its shape.
                        readonly property bool wide: cell.gif.shape > frame.width / frame.height
                        readonly property real sharp: Screen.devicePixelRatio
                        anchors.centerIn: parent
                        width: wide ? frame.height * cell.gif.shape : frame.width
                        height: wide ? frame.height : frame.width / cell.gif.shape
                        source: cell.gif.source
                        sourceSize: Qt.size(Math.round(width * sharp), Math.round(height * sharp))
                    }
                    Loader {
                        active: cell.gif.url !== "" && (cell.hovered || cell.visualFocus)
                        anchors.fill: still
                        sourceComponent: FilmView {
                            messages: page.messages
                            url: cell.gif.url
                            loops: true
                        }
                    }
                }
            }
        }
    }
    Text {
        anchors.centerIn: grid
        width: parent.width - 60
        visible: grid.count === 0 && !picker.loading
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: picker.failed ? Words.of("gifs.failed") : Words.of("gifs.notFound")
        color: Theme.dim
        font.pixelSize: 14
    }
}
