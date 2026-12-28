import QtQuick
import QtQuick.Controls.Basic

// A PDF over the whole window. A program of its own reads it, which can do nothing else.
Popup {
    id: viewer

    required property MessageModel keeper
    required property var localId
    required property string url
    required property string name
    property real zoom: 1
    // The page on which something is marked.
    property PictureText marked: null
    signal saveChosen()
    signal textSaved(string path)
    signal textFailed(string why)

    objectName: "pdfViewer"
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
        Keys.onUpPressed: pages.flick(0, 900)
        Keys.onDownPressed: pages.flick(0, -900)
        Keys.onPressed: event => {
            if (event.matches(StandardKey.Copy))
                viewer.marked?.copy();
            else if (event.matches(StandardKey.SelectAll))
                pages.currentLetters?.pickAll();
            else if (event.key === Qt.Key_PageDown || event.key === Qt.Key_Space)
                pages.turn(1);
            else if (event.key === Qt.Key_PageUp)
                pages.turn(-1);
            else
                return;
            event.accepted = true;
        }

        PdfReader {
            id: document
            messages: viewer.keeper
            url: viewer.url
            name: viewer.name
            onTextSaved: path => viewer.textSaved(path)
            onTextFailed: why => viewer.textFailed(why)
        }

        ListView {
            id: pages
            objectName: "pdfPages"

            readonly property real pageWidth: Math.round(Math.min(width - 80, 900) * viewer.zoom)
            readonly property var currentLetters: itemAtIndex(currentPage)?.letters ?? null
            readonly property int currentPage: {
                contentY; // Whenever it moves.
                return Math.max(0, indexAt(contentWidth / 2, contentY + height / 2));
            }
            function turn(step) {
                positionViewAtIndex(Math.max(0, Math.min(count - 1, currentPage + step)), ListView.Beginning);
            }

            anchors { fill: parent; topMargin: 72 }
            contentWidth: Math.max(width, pageWidth + 40)
            flickableDirection: Flickable.AutoFlickIfNeeded
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            model: document.count
            cacheBuffer: Math.max(0, height)
            ScrollBar.vertical: ScrollBar {}

            delegate: Item {
                id: leaf
                required property int index
                readonly property PictureText letters: PictureText {
                    messages: viewer.keeper
                    reader: document
                    automatic: true
                    source: "page " + leaf.index
                }

                width: pages.contentWidth
                height: paper.height + 16

                Rectangle {
                    id: paper
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: pages.pageWidth
                    height: Math.round(width * (document.shape(leaf.index) || 1.414))
                    color: "#ffffff"

                    PdfPage {
                        objectName: "pdfPage " + leaf.index
                        anchors.fill: parent
                        reader: document
                        page: leaf.index
                    }
                    Letters {
                        anchors.fill: parent
                        letters: leaf.letters
                        onBegun: {
                            if (viewer.marked && viewer.marked !== leaf.letters)
                                viewer.marked.clear();
                            viewer.marked = leaf.letters;
                        }
                        onMenuWanted: (x, y) => {
                            const at = mapToItem(hall, x, y);
                            menu.x = Math.min(at.x, viewer.width - menu.width - 8);
                            menu.y = Math.min(at.y, viewer.height - menu.height - 8);
                            menu.open();
                        }
                    }
                }
            }
            WheelHandler {
                acceptedModifiers: Qt.ControlModifier
                onWheel: event => viewer.zoom = Math.max(0.5, Math.min(4, viewer.zoom * (event.angleDelta.y > 0 ? 1.15 : 1 / 1.15)))
            }
        }
        Text {
            objectName: "pdfTrouble"
            anchors.centerIn: parent
            width: Math.min(parent.width - 80, 460)
            visible: text !== ""
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: document.trouble ? Words.of(document.trouble) : document.loading ? Words.of("app.loading") : ""
            color: "#ffffff"
            font.pixelSize: 15
            lineHeight: 1.2
        }
        PopupMenu {
            id: menu
            actions: [
                { name: "copyWords", icon: "copy", text: Words.of("message.copy"), run: () => viewer.marked?.copy() },
                { name: "pickAll", icon: "format", text: Words.of("pdf.pickPage"), run: () => viewer.marked?.pickAll() }
            ]
        }
        Text {
            anchors { left: parent.left; leftMargin: 24; right: buttons.left; rightMargin: 16; top: parent.top; topMargin: 16 }
            height: 44
            verticalAlignment: Text.AlignVCenter
            text: viewer.name + (document.count > 0 ? "   ·   " + (pages.currentPage + 1) + " / " + document.count : "")
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
            color: "#ffffff"
            font.pixelSize: 15
        }
        Row {
            id: buttons
            anchors { right: parent.right; top: parent.top; margins: 16 }
            spacing: 10

            OverlayButton {
                objectName: "savePdfText"
                visible: document.count > 0
                enabled: !document.saving
                opacity: enabled ? 1 : 0.5
                letters: "TXT"
                text: Words.of("pdf.saveText")
                onClicked: {
                    document.saveText();
                    hall.forceActiveFocus();
                }
            }
            OverlayButton {
                objectName: "savePdf"
                drawing: "save"
                text: Words.of("pdf.save")
                onClicked: viewer.saveChosen()
            }
            OverlayButton {
                objectName: "closePdf"
                drawing: "close"
                text: Words.of("app.close")
                onClicked: viewer.close()
            }
        }
    }
}
