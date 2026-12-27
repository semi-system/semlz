import QtQuick
import QtQuick.Controls.Basic

// A picture of which a part is chosen with the mouse, and drawn onto. A click takes all of it, Escape none.
Item {
    id: view

    property alias source: picture.source
    required property ScreenGrab grab
    required property int shot
    // In parts of the picture's size.
    signal chosen(rect part, ShotMarks marks)
    signal cancelled()

    property point from
    property point to
    property bool dragging
    readonly property rect area: Qt.rect(Math.min(from.x, to.x), Math.min(from.y, to.y), Math.abs(to.x - from.x), Math.abs(to.y - from.y))
    readonly property bool hasArea: area.width > 4 && area.height > 4

    function accept() {
        letters.finish();
        view.chosen(hasArea ? Qt.rect(area.x / width, area.y / height, area.width / width, area.height / height) : Qt.rect(0, 0, 1, 1), marks);
    }
    function inside(x, y) {
        return Qt.point(Math.max(area.x, Math.min(area.x + area.width, x)), Math.max(area.y, Math.min(area.y + area.height, y)));
    }

    focus: true
    Keys.onEscapePressed: view.cancelled()
    Keys.onReturnPressed: view.accept()
    Keys.onEnterPressed: view.accept()
    Keys.onPressed: event => {
        if (event.matches(StandardKey.Undo)) {
            marks.undo();
            event.accepted = true;
        }
    }

    Image {
        id: picture
        anchors.fill: parent
        cache: false
    }
    ShotMarks {
        id: marks
        objectName: "marks"
        visible: view.hasArea
        x: view.area.x
        y: view.area.y
        width: view.area.width
        height: view.area.height
        grab: view.grab
        shot: view.shot
        whole: Qt.size(view.width, view.height)
        onToolChanged: letters.finish()
    }
    // Four pieces around the chosen part, or one over everything.
    component Shade: Rectangle { color: "#80000000" }
    Shade { width: parent.width; height: view.hasArea ? view.area.y : parent.height }
    Shade { visible: view.hasArea; y: view.area.y + view.area.height; width: parent.width; height: parent.height - y }
    Shade { visible: view.hasArea; y: view.area.y; width: view.area.x; height: view.area.height }
    Shade { visible: view.hasArea; x: view.area.x + view.area.width; y: view.area.y; width: parent.width - x; height: view.area.height }
    Rectangle {
        visible: view.hasArea
        x: view.area.x - 1
        y: view.area.y - 1
        width: view.area.width + 2
        height: view.area.height + 2
        color: "transparent"
        border { width: 1; color: "#5b9cf0" }
    }
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        cursorShape: Qt.CrossCursor
        onPressed: mouse => {
            if (mouse.button === Qt.RightButton)
                return view.cancelled();
            if (marks.tool === ShotMarks.Text)
                return letters.start(view.inside(mouse.x, mouse.y));
            if (marks.tool !== ShotMarks.None)
                return marks.begin(view.inside(mouse.x, mouse.y));
            view.from = view.to = Qt.point(mouse.x, mouse.y);
            view.dragging = true;
        }
        onPositionChanged: mouse => {
            if (marks.tool !== ShotMarks.None)
                marks.drag(view.inside(mouse.x, mouse.y));
            else if (view.dragging)
                view.to = Qt.point(Math.max(0, Math.min(width, mouse.x)), Math.max(0, Math.min(height, mouse.y)));
        }
        onReleased: mouse => {
            marks.end();
            if (!view.dragging)
                return;
            view.dragging = false;
            if (!view.hasArea)
                view.accept();
        }
    }
    Rectangle {
        anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 24 }
        visible: !view.hasArea && !view.dragging
        width: hint.implicitWidth + 32
        height: 40
        radius: 20
        color: "#cc101214"
        Text {
            id: hint
            anchors.centerIn: parent
            text: Words.of("screen.hint")
            textFormat: Text.PlainText
            color: "#ffffff"
            font.pixelSize: 14
        }
    }
    TextInput {
        id: letters
        objectName: "letters"
        // What is typed is drawn once it is finished, by a click elsewhere or Enter.
        function start(at) {
            finish();
            x = at.x;
            y = at.y;
            visible = true;
            forceActiveFocus();
        }
        function finish() {
            if (!visible)
                return;
            marks.write(Qt.point(x, y), text);
            stop();
        }
        function stop() {
            clear();
            visible = false;
            view.forceActiveFocus();
        }
        visible: false
        width: Math.max(12, contentWidth + 4)
        color: marks.color
        font { pixelSize: 20; weight: Font.DemiBold }
        Keys.onEscapePressed: stop()
        Keys.onReturnPressed: finish()
        Keys.onEnterPressed: finish()
        Rectangle {
            anchors { fill: parent; margins: -3 }
            color: "transparent"
            border { width: 1; color: marks.color }
            opacity: 0.6
        }
    }
    CutTools {
        id: tools
        marks: marks
        visible: buttons.visible
        x: Math.max(8, Math.min(parent.width - width - buttons.width - 16, view.area.x + view.area.width - width - buttons.width - 8))
        y: buttons.y
    }
    Row {
        id: buttons
        visible: view.hasArea && !view.dragging
        spacing: 8
        // Below the part, or inside of it if there is no room.
        x: tools.x + tools.width + 8
        y: view.area.y + view.area.height + 12 + height < parent.height ? view.area.y + view.area.height + 12 : view.area.y + view.area.height - height - 12

        ActionButton {
            objectName: "cancelCut"
            text: Words.of("app.cancel")
            onClicked: view.cancelled()
        }
        ActionButton {
            objectName: "acceptCut"
            kind: "main"
            text: Words.of("screen.use")
            onClicked: view.accept()
        }
    }
}
