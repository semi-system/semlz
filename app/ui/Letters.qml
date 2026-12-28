import QtQuick

// Lies over a picture, so that the words in it can be marked like in a text. Everything beside them belongs to the picture.
MouseArea {
    id: pointer
    objectName: "letters"

    required property PictureText letters
    // Somebody begins to mark something.
    signal begun()
    signal menuWanted(real x, real y)

    property bool picking
    readonly property point place: Qt.point(mouseX / width, mouseY / height)

    enabled: letters.hasWords
    hoverEnabled: true
    acceptedButtons: Qt.LeftButton | Qt.RightButton
    cursorShape: picking || (containsMouse && letters.isWord(place)) ? Qt.IBeamCursor : Qt.ArrowCursor
    preventStealing: picking
    onPressed: mouse => {
        if (mouse.button === Qt.RightButton) {
            if (!letters.isPicked(place) && letters.isWord(place)) {
                begun();
                letters.pickWord(place);
            }
            mouse.accepted = letters.picked.length > 0;
            if (mouse.accepted)
                menuWanted(mouse.x, mouse.y);
            return;
        }
        picking = letters.isWord(place);
        // The first click beside the words only takes the marks away.
        mouse.accepted = picking || letters.picked.length > 0;
        letters.clear();
        if (picking) {
            begun();
            letters.begin(place);
        }
    }
    onPositionChanged: if (picking) letters.extend(place)
    onReleased: picking = false
    onCanceled: picking = false
    onDoubleClicked: mouse => {
        mouse.accepted = letters.isWord(place);
        if (mouse.accepted) {
            begun();
            letters.pickWord(place);
        }
    }

    Repeater {
        model: pointer.letters.picked

        Rectangle {
            required property rect modelData
            objectName: "pickedWords"
            x: modelData.x * pointer.width - 1
            y: modelData.y * pointer.height - 1
            width: modelData.width * pointer.width + 2
            height: modelData.height * pointer.height + 2
            color: Theme.accent
            opacity: 0.35
        }
    }
}
