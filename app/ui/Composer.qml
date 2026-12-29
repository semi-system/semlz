import QtQuick
import QtQuick.Controls.Basic

Item {
    id: composer

    // Which conversation the text belongs to. Every one keeps its own unfinished text.
    property string conversation
    property bool ready: true
    // In an encrypted conversation the service is not asked about what is written.
    property bool sealed
    property string placeholder
    // Keeps the unfinished texts, also while this view is gone.
    required property MessageModel drafts
    // What is being answered, as from MessageModel.quoted, or null.
    property var answering: null
    // `people` are those whose names were chosen after an @.
    // `styles` say how parts of the text look.
    // `due` is a time in ms, or 0 for now.
    // `paths` are the files that go along.
    signal submitted(string text, var people, var styles, double due, var page, var paths)
    signal laterWanted()
    // Nothing is marked here, but maybe elsewhere.
    signal copyWanted()
    signal picturesWanted()
    signal filesWanted()
    signal reminderWanted()
    // Only groups have a board for them.
    property bool grouped
    signal pollWanted()
    signal noteWanted()
    signal contactWanted()
    signal screenTroubled()
    // Something other than text is to be pasted.
    signal filesPasted(var urls)

    signal recordingTroubled(int trouble)

    property string shown

    // What goes along with the text, as from MessageModel.describeFiles.
    property var files: []
    // The files of conversations that are not shown now.
    property var laidAside: ({})
    readonly property real filesHeight: files.length > 0 ? 116 : 0
    function attach(more) {
        files = files.concat(more.filter(file => !files.some(known => known.path === file.path)));
        focusInput();
    }

    readonly property bool recording: recorder.active
    readonly property real fieldHeight: recording ? 44 : Math.max(44, Math.min(160, input.implicitHeight))
    implicitHeight: fieldHeight + filesHeight + 24 + (answering || preview.active ? 60 : 0) + (tools.visible ? 40 : 0) + (formatting ? 38 : 0)
    property bool formatting

    onConversationChanged: {
        answering = null;
        drafts.keepDraft(shown, input.text);
        // What was chosen for one conversation must not go to another.
        laidAside[shown] = files;
        files = laidAside[conversation] ?? [];
        shown = conversation;
        input.text = drafts.draft(shown);
        input.cursorPosition = input.length;
        focusInput();
    }
    onReadyChanged: focusInput()
    Component.onDestruction: drafts.keepDraft(shown, input.text)

    Connections {
        target: composer.drafts
        function onSendFailed(conversation, text) {
            if (conversation === composer.shown)
                input.text = composer.drafts.joined(text, input.text);
        }
    }

    onAnsweringChanged: focusInput()

    function focusInput() {
        if (ready && conversation !== "")
            input.forceActiveFocus();
    }
    function call(person) {
        const at = input.callStart;
        input.remove(at, input.cursorPosition);
        input.insert(at, "@" + person.name + " ");
        input.people = input.people.concat([person]);
    }
    function prepare(message) {
        input.text = message.text;
        input.cursorPosition = input.length;
    }
    function openPanel(section) {
        if (!turn.opens() && panel.section === section)
            return;
        panel.section = section;
        panel.active = true;
    }
    function submit(due = 0) {
        if (!ready)
            return;
        if (recording)
            return recorder.send();
        // The word that an input method is still putting together belongs to the message.
        Qt.inputMethod.commit();
        const at = input.cursorPosition;
        const text = input.text.slice(0, at) + input.preeditText + input.text.slice(at);
        const paths = files.map(file => file.path);
        if (text.trim() === "" && paths.length === 0)
            return;
        const styles = input.preeditText === "" ? formatter.styles() : [];
        const page = look.page;
        Qt.inputMethod.reset();
        input.clear();
        files = [];
        submitted(text, input.people, styles, due, page, paths);
        input.people = [];
        formatter.reset();
        answering = null;
    }

    readonly property VoiceRecorder recorder: VoiceRecorder {
        messages: composer.drafts
        onFailed: trouble => composer.recordingTroubled(trouble)
        onActiveChanged: if (!active) composer.focusInput()
    }
    readonly property Formatter formatter: Formatter {
        of: input.textDocument
        selectionStart: input.selectionStart
        selectionEnd: input.selectionEnd
        pixelSize: input.font.pixelSize
        people: input.people
        nameColor: Theme.accent
    }
    Loader {
        id: names
        active: input.callStart >= 0 && composer.drafts.members.length > 0
        x: 16
        y: -height - 4
        sourceComponent: MentionList {
            visible: found.length > 0
            members: composer.drafts.members
            wanted: input.text.slice(input.callStart + 1, input.cursorPosition)
            onChosen: person => {
                composer.call(person);
                composer.focusInput();
            }
        }
    }
    readonly property LinkLook look: LinkLook {
        messages: composer.drafts
        text: input.text
        active: Preferences.previewLinks && composer.ready && !composer.sealed && !composer.answering && composer.files.length === 0
    }
    readonly property StickerHints hints: StickerHints {
        messages: composer.drafts
        text: input.text
        active: Preferences.suggestStickers && composer.ready && !composer.sealed && !composer.answering && composer.files.length === 0 && !panel.active
    }
    Loader {
        active: composer.hints.stickers.length > 0 && !composer.recording && !composer.picker
        x: 16
        y: -height - 4
        sourceComponent: StickerStrip {
            hints: composer.hints
            most: composer.width - 32
            // It takes the place of the words.
            onChosen: place => {
                composer.hints.send(place);
                input.clear();
                composer.focusInput();
            }
        }
    }
    readonly property QuickMessages quick: QuickMessages { messages: composer.drafts }
    Loader {
        id: prepared
        active: input.isQuick
        x: 16
        y: -height - 4
        sourceComponent: QuickList {
            quick: composer.quick
            wanted: input.text.slice(1)
            onChosen: message => {
                composer.prepare(message);
                composer.focusInput();
            }
            onEditChosen: quickDialog.active = true
        }
    }
    Loader {
        id: quickDialog
        active: false
        sourceComponent: QuickDialog {
            quick: composer.quick
            visible: true
            onClosed: {
                quickDialog.active = false;
                composer.focusInput();
            }
        }
    }
    // The list above the field from which something can be chosen with the keys, or null.
    readonly property var picker: [names, prepared].find(list => list.active && list.item?.found.length > 0)?.item ?? null
    function pick(entry) {
        if (picker === names.item)
            call(entry);
        else
            prepare(entry);
    }
    Turn { id: turn; open: panel.active }
    // Created when opened and gone when closed.
    Loader {
        id: panel
        property string section
        active: false
        sourceComponent: StickerPanel {
            messages: composer.drafts
            section: panel.section
            x: 12
            y: -height - 6
            visible: true
            onClosed: {
                panel.active = false;
                composer.focusInput();
            }
            onEmojiChosen: emoji => input.insert(input.cursorPosition, emoji)
            // Signs are only a face if they stand alone.
            onSignsChosen: signs => {
                const before = input.getText(input.cursorPosition - 1, input.cursorPosition);
                input.insert(input.cursorPosition, (before.trim() ? " " : "") + signs + " ");
            }
        }
    }
    ScreenCutter {
        id: screen
        objectName: "screenCutter"
        onPicked: file => composer.filesPasted([file])
        onRefused: composer.screenTroubled()
    }
    Shortcut {
        id: cutKeys
        enabled: composer.ready
        sequence: "Ctrl+Shift+S"
        onActivated: screen.start()
    }
    Row {
        id: tools
        visible: composer.ready
        x: 14
        y: 8
        spacing: 4

        IconButton {
            id: stickerButton
            objectName: "chooseSticker"
            drawing: "sticker"
            text: Words.of("composer.stickers")
            ink: panel.active && panel.section === "stickers" ? Theme.accent : Theme.dim
            onPressed: turn.press()
            onClicked: composer.openPanel("stickers")
        }
        IconButton {
            objectName: "choosePictures"
            drawing: "image"
            text: Words.of("composer.sendPictures")
            onClicked: composer.picturesWanted()
        }
        IconButton {
            objectName: "cutScreen"
            drawing: "cut"
            text: Words.of("screen.cut") + " (" + cutKeys.nativeText + ")"
            onClicked: screen.start()
        }
        IconButton {
            objectName: "chooseFiles"
            drawing: "clip"
            text: Words.of("composer.sendFiles")
            onClicked: composer.filesWanted()
        }
        IconButton {
            objectName: "format"
            focusPolicy: Qt.TabFocus
            drawing: "format"
            text: Words.of("format.title")
            ink: composer.formatting ? Theme.accent : Theme.dim
            onClicked: composer.formatting = !composer.formatting
        }
        IconButton {
            objectName: "record"
            drawing: "microphone"
            text: Words.of("voice.record")
            ink: composer.recording ? Theme.accent : Theme.dim
            enabled: !composer.recording
            onClicked: recorder.start()
        }
        IconButton {
            objectName: "sendContact"
            drawing: "card"
            text: Words.of("composer.sendContact")
            onClicked: composer.contactWanted()
        }
        IconButton {
            objectName: "remind"
            drawing: "clock"
            text: Words.of("composer.remind")
            onClicked: composer.reminderWanted()
        }
        IconButton {
            objectName: "makePoll"
            visible: composer.grouped
            drawing: "poll"
            text: Words.of("poll.create")
            onClicked: composer.pollWanted()
        }
        IconButton {
            objectName: "makeNote"
            visible: composer.grouped
            drawing: "note"
            text: Words.of("note.create")
            onClicked: composer.noteWanted()
        }
    }
    Loader {
        active: composer.formatting
        visible: !composer.recording
        x: 14
        y: field.y - 38
        sourceComponent: FormatBar { formatter: composer.formatter }
    }
    Loader {
        id: preview
        active: composer.look.page.url !== undefined && !composer.recording
        anchors { left: parent.left; right: parent.right; leftMargin: 16; rightMargin: 16 }
        y: tools.visible ? 48 : 8
        sourceComponent: LinkCard {
            page: composer.look.page
            onDismissed: {
                composer.look.dismiss();
                composer.focusInput();
            }
        }
    }
    Loader {
        active: composer.answering !== null
        anchors { left: parent.left; right: parent.right; leftMargin: 16; rightMargin: 16 }
        y: tools.visible ? 48 : 8
        sourceComponent: Rectangle {
            height: 52
            radius: 10
            color: Theme.field

            Rectangle {
                x: 10
                y: 9
                width: 3
                height: 34
                radius: 1.5
                color: Theme.accent
            }
            Text {
                objectName: "answering"
                anchors { left: parent.left; leftMargin: 22; right: cancel.left; rightMargin: 8 }
                y: 7
                text: Words.of("composer.answering", { name: composer.answering?.name || Theme.unnamed })
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font { pixelSize: 13; weight: Font.DemiBold }
            }
            Text {
                anchors { left: parent.left; leftMargin: 22; right: cancel.left; rightMargin: 8 }
                y: 27
                text: composer.answering?.text ?? ""
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.dim
                font.pixelSize: 13
            }
            AbstractButton {
                id: cancel
                objectName: "cancelAnswer"
                anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                width: 34
                height: 34
                text: Words.of("composer.stopAnswering")
                onClicked: composer.answering = null
                background: Rectangle {
                    radius: 17
                    color: cancel.hovered || cancel.visualFocus ? Theme.hover : "transparent"
                }
                Icon {
                    anchors.centerIn: parent
                    name: "close"
                    size: 16
                }
            }
        }
    }
    Loader {
        active: composer.recording
        anchors.fill: field
        sourceComponent: RecordingBar {
            recorder: composer.recorder
            Component.onCompleted: forceActiveFocus()
        }
    }
    Rectangle {
        id: field
        visible: !composer.recording
        anchors { left: parent.left; right: sendButton.left; bottom: parent.bottom; bottomMargin: 12 + composer.filesHeight; leftMargin: 16; rightMargin: 10 }
        height: composer.fieldHeight
        radius: 22
        color: Theme.field

        IconButton {
            id: faceButton
            objectName: "chooseEmoji"
            visible: composer.ready
            anchors { right: parent.right; rightMargin: 6; bottom: parent.bottom; bottomMargin: 5 }
            drawing: "face"
            text: Words.of("composer.emoji")
            onPressed: turn.press()
            onClicked: composer.openPanel("emoji")
        }
        IconButton {
            id: laterButton
            objectName: "sendLater"
            anchors { right: faceButton.left; bottom: parent.bottom; bottomMargin: 5 }
            visible: composer.ready && input.text.trim() !== "" && composer.files.length === 0 // Only texts can wait.
            drawing: "later"
            text: Words.of("later.title")
            onClicked: composer.laterWanted()
        }
        ScrollView {
            // As much room as both buttons take, so that the text does not move when the second one comes.
            anchors { fill: parent; leftMargin: 8; rightMargin: 78 }

            TextArea {
                id: input
                objectName: "input"
                enabled: composer.ready
                placeholderText: composer.placeholder
                placeholderTextColor: Theme.dim
                textFormat: TextEdit.PlainText
                wrapMode: TextArea.Wrap
                persistentSelection: true // For the buttons that change how it looks.
                color: Theme.text
                selectionColor: Theme.accent
                selectedTextColor: Theme.accentText
                font.pixelSize: 15
                topPadding: 12
                bottomPadding: 12
                background: null

                property var people: []
                // Where the @ stands that a name is being written after, or -1.
                readonly property int callStart: {
                    if (composer.drafts.conversationKey[0] !== "g")
                        return -1;
                    const before = text.slice(0, cursorPosition);
                    const at = before.lastIndexOf("@");
                    const fresh = at === 0 || /\s/.test(before[at - 1] ?? "");
                    return at >= 0 && fresh && !/\n/.test(before.slice(at)) && before.length - at < 30 ? at : -1;
                }
                readonly property bool isQuick: /^\/\S*$/.test(text)
                onIsQuickChanged: if (isQuick) composer.quick.load()
                onCallStartChanged: if (callStart >= 0) composer.drafts.loadMembers()
                onTextChanged: if (text !== "") composer.drafts.wrote()
                Keys.onPressed: event => {
                    const list = composer.picker;
                    if (list) {
                        const step = event.key === Qt.Key_Down ? 1 : event.key === Qt.Key_Up ? -1 : 0;
                        if (step !== 0)
                            list.current = Math.max(0, Math.min(list.found.length - 1, list.current + step));
                        else if ([Qt.Key_Return, Qt.Key_Enter, Qt.Key_Tab].includes(event.key) && !inputMethodComposing)
                            composer.pick(list.found[Math.max(0, list.current)]);
                        if (step !== 0 || ([Qt.Key_Return, Qt.Key_Enter, Qt.Key_Tab].includes(event.key) && !inputMethodComposing)) {
                            event.accepted = true;
                            return;
                        }
                    }
                    const looks = { [Qt.Key_B]: Formatter.Bold, [Qt.Key_I]: Formatter.Italic, [Qt.Key_U]: Formatter.Underline };
                    if (event.modifiers === Qt.ControlModifier && looks[event.key] !== undefined) {
                        formatter.toggle(looks[event.key]);
                        event.accepted = true;
                        return;
                    }
                    if (event.matches(StandardKey.Copy) && selectedText === "") {
                        composer.copyWanted();
                        event.accepted = true;
                        return;
                    }
                    if (event.matches(StandardKey.Paste)) {
                        const files = composer.drafts.copiedFiles();
                        if (files.length > 0) {
                            event.accepted = true;
                            composer.filesPasted(files);
                        }
                        return;
                    }
                    if (event.key === Qt.Key_Escape && composer.answering) {
                        composer.answering = null;
                        event.accepted = true;
                        return;
                    }
                    const wanted = Preferences.enterSends ? !(event.modifiers & Qt.ShiftModifier) : event.modifiers & Qt.ControlModifier;
                    if ((event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter) || !wanted)
                        return;
                    event.accepted = true;
                    // While an input method is composing, Enter belongs to the word.
                    if (inputMethodComposing)
                        Qt.inputMethod.commit();
                    else
                        composer.submit();
                }
            }
        }
    }
    Loader {
        active: composer.files.length > 0
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 16; rightMargin: 16; bottomMargin: 12 }
        sourceComponent: Attached {
            files: composer.files
            onRemoved: path => {
                composer.files = composer.files.filter(file => file.path !== path);
                composer.focusInput();
            }
            onCleared: {
                composer.files = [];
                composer.focusInput();
            }
            onMoreChosen: composer.filesWanted()
        }
    }
    AbstractButton {
        id: sendButton
        objectName: "send"
        anchors { right: parent.right; rightMargin: 16; bottom: parent.bottom; bottomMargin: 12 + composer.filesHeight }
        width: 44
        height: 44
        text: Words.of("app.send")
        focusPolicy: Qt.TabFocus
        enabled: composer.ready && (composer.recording || composer.files.length > 0 || input.text.trim() !== "" || input.preeditText !== "")
        onClicked: composer.submit()
        background: Rectangle {
            radius: 22
            color: sendButton.enabled ? Theme.accent : Theme.field
            opacity: sendButton.down ? 0.75 : 1
            border { width: sendButton.visualFocus ? 2 : 0; color: Theme.text }
        }
        Icon {
            anchors.centerIn: parent
            name: "send"
            color: sendButton.enabled ? Theme.accentText : Theme.dim
        }
    }
}
