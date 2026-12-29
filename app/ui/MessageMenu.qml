import QtQuick
import QtQuick.Controls.Basic

// What can be done with one message.
Popup {
    id: menu

    // Taken from the message when the menu opens, so that it stays the same while it is open.
    required property var message
    // Whether the server can be asked for something.
    property bool ready
    signal replyChosen()
    signal reactionChosen(string icon)
    signal copyChosen()
    signal copyPictureChosen()
    signal pinChosen()
    signal forwardChosen()
    signal recallChosen()
    signal hideChosen()
    signal bringBackChosen()
    signal severalChosen()
    signal translateChosen()
    signal saveChosen()
    signal openChosen()
    signal folderChosen()
    // Among our own notes.
    signal keepChosen()
    // With the part that is marked in it.
    signal partCopyChosen()
    signal partForwardChosen()
    signal partTranslateChosen()

    readonly property bool parted: message.part !== ""
    readonly property bool settled: ready && message.onServer && !message.recalled && !parted
    readonly property var actions: (parted ? [
        { name: "copyPart", icon: "copy", text: Words.of("message.part.copy"), shown: true, run: menu.partCopyChosen },
        { name: "translatePart", icon: "globe", text: Words.of("message.part.translate"), shown: ready && message.translatable, run: menu.partTranslateChosen },
        { name: "forwardPart", icon: "forward", text: Words.of("message.part.forward"), shown: ready, run: menu.partForwardChosen }
    ] : [
        { name: "reply", icon: "reply", text: Words.of("message.answer"), shown: settled && message.answerable, run: menu.replyChosen },
        { name: "forward", icon: "forward", text: Words.of("message.forward"), shown: ready && message.forwardable, run: menu.forwardChosen },
        { name: "save", icon: "save", text: Words.of("message.save"), shown: message.savable, run: menu.saveChosen },
        { name: "open", icon: "out", text: Words.of("app.open"), shown: message.savable && message.isFile, run: menu.openChosen },
        { name: "showInFolder", icon: "folder", text: Words.of("message.showInFolder"), shown: message.savable, run: menu.folderChosen },
        { name: "keep", icon: "note", text: Words.of("message.keep", { place: Words.of("person.ownNotes") }), shown: ready && message.forwardable && message.keepable, run: menu.keepChosen },
        { name: "copy", icon: "copy", text: Words.of("message.copy"), shown: message.words, run: menu.copyChosen },
        { name: "copyPicture", icon: "image", text: Words.of("message.copyPicture"), shown: message.savable && message.isPicture, run: menu.copyPictureChosen },
        { name: "translate", icon: "globe", text: message.translated ? Words.of("message.untranslate") : Words.of("message.translate"), shown: message.translated || (ready && message.translatable), run: menu.translateChosen },
        { name: "pin", icon: "pin", text: Words.of("message.pin"), shown: settled && message.answerable, run: menu.pinChosen },
        { name: "recall", icon: "undo", text: Words.of("message.recall"), danger: true, shown: settled && message.outgoing && message.answerable, run: menu.recallChosen },
        { name: "hide", icon: "trash", text: Words.of("message.hide"), danger: true, shown: (ready || !message.onServer) && !message.sending && !message.removed, run: menu.hideChosen },
        { name: "bringBack", icon: "undo", text: Words.of("message.bringBack"), shown: message.removed, run: menu.bringBackChosen },
        { name: "several", icon: "tick", text: Words.of("message.several"), shown: ready, run: menu.severalChosen }
    ]).filter(action => action.shown)
    // The same codes as in the engine.
    readonly property var icons: [["/-heart", "❤️"], ["/-strong", "👍"], [":>", "😆"], [":o", "😮"], [":-((", "😭"], [":-h", "😡"]]

    objectName: "messageMenu"
    padding: 0
    focus: true
    background: null

    contentItem: Column {
        spacing: 8

        Rectangle {
            visible: menu.settled
            width: reactions.width + 20
            height: 46
            radius: 23
            color: Theme.card
            border { width: 1; color: Theme.line }

            Row {
                id: reactions
                anchors.centerIn: parent

                Repeater {
                    model: menu.settled ? menu.icons : []

                    AbstractButton {
                        id: reaction
                        required property var modelData
                        readonly property bool mine: menu.message.mine.includes(modelData[0])

                        objectName: "react " + modelData[0]
                        width: 38
                        height: 38
                        text: modelData[1]
                        onClicked: {
                            menu.reactionChosen(modelData[0]);
                            menu.close();
                        }
                        background: Rectangle {
                            radius: 19
                            color: reaction.mine ? Theme.selected : reaction.hovered ? Theme.hover : "transparent"
                            border { width: reaction.visualFocus ? 2 : 0; color: Theme.accent }
                        }
                        contentItem: Item {
                            FaceMark {
                                anchors.centerIn: parent
                                face: reaction.text
                                signs: reaction.modelData[0]
                                size: source ? 26 : 21
                            }
                        }
                    }
                }
            }
        }
        MenuList {
            visible: menu.actions.length > 0
            actions: menu.actions
            onFinished: menu.close()
        }
    }
}
