import QtQml

// Lets a button close what it has opened. A list goes away by itself as soon as the mouse is pressed outside of it, and that
// is where the button is: without this, letting go would open the list once more.
QtObject {
    id: turn

    // Whether the list is there.
    property bool open
    property real closed: 0
    property bool skips

    onOpenChanged: if (!open) closed = Date.now()

    // To be told when the button is pressed, and asked when it is clicked.
    function press() {
        // Both happen within one event of the mouse. What was closed otherwise a moment ago may be opened again.
        skips = Date.now() - closed < 30;
    }
    function opens() {
        const again = skips;
        skips = false;
        return !again && !open;
    }
}
