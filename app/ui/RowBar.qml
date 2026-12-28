import QtQuick
import QtQuick.Controls.Basic

// A scroll bar for messages, row 0 at the bottom. The usual one goes by the height of everything, which is guessed again
// whenever other rows are created: what is shown jumped back and forth while someone pulled it. This one counts rows.
ScrollBar {
    id: bar

    required property var view
    // Where we are, from 0 at the oldest row to 1 at the newest.
    property real place: 1
    // During a pull: how many rows there were, and which one was the newest. Others may be loaded meanwhile.
    property int rows
    property var newest

    parent: view
    anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
    orientation: Qt.Vertical
    policy: view.contentHeight > view.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
    active: view.moving || wheel.running || hovered || pressed
    size: Math.max(0.08, Math.min(1, 10 / Math.max(1, view.count)))

    Glide {
        id: wheel
        view: bar.view
    }

    // The row at that height of the view. The fraction is how much of it is below.
    function rowAt(y) {
        const at = view.contentY + y;
        const row = view.indexAt(1, at);
        if (row < 0)
            return at < view.originY + view.contentHeight / 2 ? view.count : 0;
        const item = view.itemAtIndex(row);
        return row + 1 - (at - item.y) / item.height;
    }
    // At the very top the top of the view counts, at the very bottom its bottom, and between them what is between.
    function look() {
        if (pressed || view.height <= 0)
            return;
        let [from, to] = [0, 1];
        if (view.toNewest < 1)
            from = 1;
        else if (view.toOldest < 1)
            to = 0;
        else {
            for (let step = 0; step < 12; ++step) {
                const middle = (from + to) / 2;
                if (rowAt(middle * view.height) < (1 - middle) * view.count)
                    from = middle;
                else
                    to = middle;
            }
        }
        place = (from + to) / 2;
        position = place * (1 - size);
    }
    function go() {
        place = Math.max(0, Math.min(1, position / (1 - size)));
        const wanted = (1 - place) * rows;
        const row = Math.min(rows - 1, Math.floor(wanted));
        const index = Math.max(0, view.model.rowOf(newest)) + row;
        view.positionViewAtIndex(index, ListView.Contain);
        const item = view.itemAtIndex(index);
        if (item)
            view.contentY = item.y + item.height * (row + 1 - wanted) - place * view.height;
    }
    onPressedChanged: {
        if (pressed) {
            wheel.stop();
            rows = view.count;
            newest = view.model.idAt(0);
        } else {
            look();
        }
    }
    onPositionChanged: if (pressed) go()
    onSizeChanged: look()
    Component.onCompleted: look()
    Connections {
        target: bar.view
        function onContentYChanged() { bar.look(); }
        function onContentHeightChanged() { bar.look(); }
        function onHeightChanged() { bar.look(); }
    }
}
