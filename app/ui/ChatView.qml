import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs

Rectangle {
    id: view

    required property AppLock appLock
    required property AccountController accounts
    required property ContactModel contacts
    required property ConversationModel conversations
    required property MessageModel messages
    required property CallController call
    readonly property string title: {
        // Names can change while a conversation is open.
        if (conversations.revision < 0 || contacts.revision < 0)
            return "";
        const key = messages.conversationKey;
        return conversations.titleOf(key) || contacts.nameOf(key) || (met.key === key && met.name) || Theme.unnamed;
    }
    // Whose card led here. Before the first message, no list has a person who is no friend.
    property var met: ({ key: "", name: "", face: "" })
    readonly property string face: {
        if (conversations.revision < 0 || contacts.revision < 0)
            return "";
        const key = messages.conversationKey;
        return contacts.avatarOf(key) || conversations.avatarOf(key) || (met.key === key ? met.face : "");
    }
    readonly property bool atPeople: rail.section === "people"
    readonly property bool atSettings: rail.section === "settings"
    // Hidden, and nobody has entered the digits.
    readonly property bool covered: conversations.revision >= 0 && conversations.isCovered(messages.conversationKey)
    readonly property bool chosen: messages.conversationKey !== "" && !covered
    readonly property bool signedOut: accounts.status === AccountController.Expired
    readonly property bool ended: signedOut || accounts.status === AccountController.Unavailable
    signal loginChosen()
    signal newAccountChosen()
    signal reminderRefused()
    signal pinRefused()
    signal voiceTroubled(int trouble)
    signal recordingTroubled(int trouble)
    signal screenTroubled()
    // The key of a text to be shown for a moment.
    signal toldOf(string key)
    // The person ended the session and does not want to see the messages now.
    signal signedOutHere()

    // Lays files beside the text that is being written.
    function offerFiles(urls) {
        const files = messages.describeFiles(urls);
        if (files.length > 0 && composer.ready)
            composer.attach(files);
    }
    // The one that was open last.
    property string settingsPage: "account"
    readonly property bool finding: !atPeople && (search.text.trim() !== "" || search.within !== "")
    function endSearch() {
        search.clear();
        search.within = "";
        contacts.filter = "";
    }
    // The list of people has a filter of its own.
    onAtPeopleChanged: endSearch()
    // All that can be opened goes through these three, from wherever it was chosen. `list` is the messages, or what a
    // conversation shares: it knows the message and saves its file. The viewers themselves always belong to the messages.
    function openPicture(list, localId) {
        viewer.list = list;
        viewer.pictures = list.allPictures();
        viewer.start = viewer.pictures.findIndex(picture => picture.localId === localId);
        viewer.active = viewer.start >= 0;
    }
    // Opens the panel and does something there.
    function inPanel(act) {
        panel.wanted = true;
        Qt.callLater(() => {
            if (panel.item)
                act(panel.item);
        });
    }
    function showBoard() {
        inPanel(shown => shown.page = "board");
    }
    // One that belongs to no message.
    function showPicture(source, otherwise) {
        viewer.list = null;
        viewer.pictures = [{ source: source, otherwise: otherwise }];
        viewer.start = 0;
        viewer.active = true;
    }
    function openFilm(list, localId, url) {
        voicePlayer.stop();
        filmViewer.list = list;
        filmViewer.localId = localId;
        filmViewer.url = url;
        filmViewer.active = true;
    }
    function openFile(list, localId) {
        const file = list.readable(localId);
        if (!file.url)
            return list.saveFile(localId);
        pdfViewer.list = list;
        pdfViewer.localId = localId;
        pdfViewer.file = file;
        pdfViewer.active = true;
    }
    function openLink(url) {
        if (groups.isLink(url)) {
            groups.look(url);
        } else if (messages.doubtAbout(url) !== "") {
            linkQuestion.url = url;
            linkQuestion.active = true;
            linkQuestion.item.open();
        } else {
            Qt.openUrlExternally(url);
        }
    }
    function chooseFiles(picturesOnly) {
        chooser.picturesOnly = picturesOnly;
        chooser.active = true;
        chooser.item.open();
    }

    color: Theme.window
    // Whoever puts the window away is done with what is hidden.
    Window.onVisibilityChanged: visibility => {
        if (visibility === Window.Hidden || visibility === Window.Minimized)
            conversations.closeHidden();
    }

    readonly property People finder: People {
        messages: view.messages
        onNobodyFound: view.toldOf("people.nobody")
        onLookingFailed: view.toldOf("people.lookingFailed")
        onFailed: view.toldOf("person.failed")
        onInvitationFailed: view.toldOf("invitation.failed")
        onDone: deed => {
            if (deed === People.Ask)
                view.toldOf("person.asked");
        }
        onShared: view.toldOf("person.shared")
        onSharingFailed: view.toldOf("message.failed.contact")
    }
    readonly property Groups groups: Groups {
        messages: view.messages
        key: panel.active || groupCard.active || groupCallDialog.active ? view.messages.conversationKey : ""
        onTroubled: trouble => view.toldOf(trouble === Groups.Partly ? "group.trouble.partly"
                                           : trouble === Groups.HasToWait ? "group.trouble.waiting"
                                           : trouble === Groups.NoSuchGroup ? "group.trouble.noGroup"
                                           : trouble === Groups.BadPicture ? "group.trouble.picture"
                                           : trouble === Groups.NoAnswer ? "group.trouble.noAnswer" : "group.trouble.refused")
        onLeft: panel.wanted = false
        onCreated: key => {
            rail.section = "chats";
            view.messages.conversationKey = key;
        }
    }
    readonly property Presence presence: Presence {
        messages: view.messages
        // Only while somebody can see it.
        active: Preferences.showPresence && !view.ended && view.Window.visibility !== Window.Hidden && view.Window.visibility !== Window.Minimized
    }
    // Goes on while something else is looked at.
    readonly property HistoryFile historyFile: HistoryFile { messages: view.messages }
    readonly property HistoryFile phoneBackup: HistoryFile { messages: view.messages }
    readonly property HistoryFile moving: HistoryFile { messages: view.messages }
    readonly property Board board: Board {
        messages: view.messages
        contacts: view.contacts
        open: panel.item?.page === "board"
        onFailed: view.toldOf("board.failed")
    }
    PersonCard {
        people: view.finder
        contacts: view.contacts
        onPictureChosen: (source, otherwise) => view.showPicture(source, otherwise)
        onShareChosen: id => {
            shareDialog.person = id;
            shareDialog.active = true;
        }
        onWriteChosen: (key, name, face) => {
            rail.section = "chats";
            view.met = { key: key, name: name, face: face };
            view.messages.conversationKey = key;
        }
    }
    Binding {
        view.messages.tellSeen: Preferences.tellSeen
        view.messages.tellTyping: Preferences.tellTyping
        view.messages.recalledStyle: Preferences.recalled
        view.messages.showRemoved: Preferences.showRemoved
    }
    Binding {
        target: view.messages
        property: "reading"
        value: view.chosen && !view.atSettings && view.Window.active
    }
    Rail {
        id: rail
        height: parent.height
        requests: view.finder.received.length + view.finder.invitations.length
        accounts: view.accounts
        onAccountChosen: {
            view.settingsPage = view.accounts.all.length > 1 ? "accounts" : "account";
            section = "settings";
        }
    }

    Rectangle {
        id: sidebar
        visible: !view.atSettings
        x: rail.width
        // While it is being pulled, and then as it was chosen.
        property real pulled
        readonly property real most: (parent.width - rail.width) * 0.42
        width: Math.min(pulled || Preferences.listWidth, most)
        height: parent.height
        color: Theme.sidebar

        Item {
            id: heading
            width: parent.width
            height: 64

            TextInputField {
                id: search
                objectName: "search"
                visible: !view.atPeople
                anchors { left: parent.left; right: parent.right; leftMargin: 12; rightMargin: 12; verticalCenter: parent.verticalCenter }
                implicitHeight: 38
                placeholderText: Words.of("app.search")
                Accessible.name: placeholderText
                // The conversation to look in, or empty for all.
                property string within
                onTextEdited: {
                    if (within === "" && view.conversations.openHidden(text))
                        view.endSearch();
                    else
                        view.contacts.filter = text;
                }
                Keys.onEscapePressed: view.endSearch()
                rightPadding: view.finding ? 38 : 14

                IconButton {
                    objectName: "endSearch"
                    visible: view.finding
                    anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    width: 30
                    height: 30
                    drawing: "close"
                    drawingSize: 16
                    text: Words.of("app.close")
                    onClicked: view.endSearch()
                }
            }
            Text {
                visible: view.atPeople
                x: 20
                height: parent.height
                verticalAlignment: Text.AlignVCenter
                text: Words.of("people.title")
                color: Theme.text
                font { pixelSize: 20; weight: Font.DemiBold }
            }
        }
        Loader {
            id: results
            anchors.fill: conversationList
            active: view.finding
            sourceComponent: SearchResults {
                contacts: view.contacts
                conversations: view.conversations
                words: search.text
                within: search.within
                withinName: view.title
                onChosen: key => {
                    view.endSearch();
                    view.messages.conversationKey = key;
                }
                onMessageChosen: (key, localId) => view.messages.openAt(key, localId)
                onEverywhereChosen: search.within = ""
            }
        }
        ListTabs {
            id: tabs
            visible: conversationList.visible && (conversationList.count > 0 || view.conversations.filter !== "")
            // Without conversations there is nothing to sort.
            height: visible ? 34 : 0
            anchors { left: parent.left; right: parent.right; top: heading.bottom }
            conversations: view.conversations
            onLabelsChosen: labelsDialog.active = true
            onPinChosen: hiddenPinDialog.choose("")
        }
        UpdateCard {
            id: update
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        }
        ConversationList {
            id: conversationList
            objectName: "conversations"
            visible: !view.atPeople && !view.finding
            anchors { left: parent.left; right: parent.right; top: tabs.bottom; bottom: update.top }
            model: view.conversations
            conversations: view.conversations
            presence: view.presence
            currentKey: view.messages.conversationKey
            reading: view.messages.reading
            onChosen: key => view.messages.conversationKey = key
            onLabelsChosen: labelsDialog.active = true
            onPinNeeded: key => hiddenPinDialog.choose(key)
            onClearChosen: key => {
                clearQuestion.key = key;
                clearQuestion.active = true;
            }
        }
        Loader {
            anchors.fill: conversationList
            active: view.atPeople
            sourceComponent: ContactList {
                contacts: view.contacts
                finder: view.finder
                onPersonChosen: id => view.finder.show(id)
                onNewGroupChosen: {
                    newGroupDialog.first = [];
                    newGroupDialog.active = true;
                }
                currentKey: view.messages.conversationKey
                onChosen: key => view.messages.conversationKey = key
            }
        }
        Column {
            anchors.centerIn: parent
            width: parent.width - 40
            spacing: 14
            visible: conversationList.visible && conversationList.count === 0 && view.accounts.complete

            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: view.conversations.filter === "unread" ? Words.of("chats.allRead")
                      : view.conversations.filter === "aside" ? Words.of("chats.noneAside")
                      : view.conversations.filter === "hidden" ? Words.of("hidden.none")
                      : view.conversations.filter !== "" ? Words.of("chats.noneWithLabel")
                      : Words.of("chats.none")
                lineHeight: 1.2
                color: Theme.dim
                font.pixelSize: 14
            }
            ActionButton {
                objectName: "findSomeone"
                visible: view.conversations.filter === ""
                anchors.horizontalCenter: parent.horizontalCenter
                text: Words.of("chats.writeToFriends")
                onClicked: rail.section = "people"
            }
        }
        Skeleton {
            anchors.fill: conversationList
            waiting: conversationList.visible && conversationList.count === 0 && !view.accounts.complete && !view.ended
        }
        Rectangle {
            anchors.right: parent.right
            width: 1
            height: parent.height
            color: Theme.line
        }
    }

    Loader {
        anchors { left: rail.right; right: parent.right; top: parent.top; bottom: parent.bottom }
        active: view.atSettings
        sourceComponent: SettingsView {
            page: view.settingsPage
            onPageChanged: view.settingsPage = page
            appLock: view.appLock
            accounts: view.accounts
            messages: view.messages
            conversations: view.conversations
            historyFile: view.historyFile
            phoneBackup: view.phoneBackup
            moving: view.moving
            call: view.call
            face: rail.face
            statusText: rail.statusText
            ended: rail.ended
            onNewAccountChosen: view.newAccountChosen()
            onAccountPicked: rail.section = "chats"
            onProfileChosen: ownProfile.active = true
            onSignOutChosen: {
                signOutQuestion.active = true;
                signOutQuestion.item.open();
            }
        }
    }
    Item {
        visible: !view.atSettings
        anchors { left: sidebar.right; right: parent.right; rightMargin: panel.beside ? panel.width : 0; top: parent.top; bottom: parent.bottom }

        StatusBanner {
            id: banner
            width: parent.width
            accounts: view.accounts
            onLoginChosen: view.loginChosen()
            onRetryChosen: view.accounts.reopen()
        }
        Text {
            anchors.centerIn: parent
            visible: !view.chosen && !view.covered
            text: Words.of("chats.choose")
            textFormat: Text.PlainText
            color: Theme.dim
            font.pixelSize: 15

            ActionButton {
                objectName: "wantHistory"
                visible: !view.ended
                anchors { top: parent.bottom; topMargin: 10; horizontalCenter: parent.horizontalCenter }
                kind: "link"
                text: Words.of("history.offer")
                onClicked: {
                    view.settingsPage = "data";
                    rail.section = "settings";
                }
            }
        }

        Loader {
            anchors { left: parent.left; right: parent.right; top: banner.bottom; bottom: parent.bottom }
            active: view.covered && !view.atSettings
            sourceComponent: HiddenDoor {
                conversations: view.conversations
            }
        }
        Item {
            anchors { left: parent.left; right: parent.right; top: banner.bottom; bottom: parent.bottom }
            visible: view.chosen

            Item {
                id: header
                width: parent.width
                height: 64

                Avatar {
                    x: 18
                    anchors.verticalCenter: parent.verticalCenter
                    width: 42
                    height: 42
                    name: view.title
                    source: view.face
                    objectName: "headerFace"
                    readonly property bool someone: view.messages.conversationKey.startsWith("d:")
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    TapHandler {
                        onTapped: {
                            if (parent.someone)
                                view.finder.show(view.messages.conversationKey.slice(2));
                            else
                                groupCard.active = true;
                        }
                    }
                    HereDot {
                        objectName: "hereInHeader"
                        visible: view.presence.revision >= 0 && view.presence.isHere(view.messages.conversationKey)
                        ground: Theme.window
                    }
                }
                Text {
                    id: name
                    objectName: "title"
                    anchors { left: parent.left; leftMargin: 72; right: translateAll.visible ? translateAll.left : sealing.visible ? sealing.left : ringWithPicture.visible ? ringWithPicture.left : details.left; rightMargin: 12; verticalCenter: parent.verticalCenter; verticalCenterOffset: lifetime.visible || here.visible ? -9 : 0 }
                    text: view.title
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.text
                    font { pixelSize: 17; weight: Font.DemiBold }
                }
                Text {
                    id: lifetime
                    objectName: "lifetime"
                    readonly property int days: view.conversations.revision >= 0 ? view.conversations.lifetimeOf(view.messages.conversationKey) : 0
                    visible: days > 0
                    anchors { left: here.visible ? here.right : name.left; leftMargin: here.visible ? 8 : 0; top: name.bottom }
                    text: Words.of("chat.lifetime", { count: days })
                    color: Theme.dim
                    font.pixelSize: 13
                }
                Text {
                    id: here
                    objectName: "presence"
                    text: view.presence.revision >= 0 ? view.presence.text(view.messages.conversationKey) : ""
                    visible: text !== ""
                    anchors { left: name.left; top: name.bottom }
                    color: Theme.dim
                    font.pixelSize: 13
                }
                IconButton {
                    id: ring
                    objectName: "startCall"
                    readonly property bool between: view.contacts.revision >= 0 && view.call.canCall(view.messages.conversationKey, view.contacts.notesKey)
                    readonly property bool inGroup: Preferences.groupCalls && view.messages.conversationKey.startsWith("g:")
                    visible: between || inGroup
                    enabled: !view.ended && !view.call.busy
                    anchors { right: details.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    drawing: "call"
                    text: Words.of("call.start")
                    onClicked: inGroup ? groupCallDialog.ask(false) : view.call.call(view.accounts.current, view.messages.conversationKey)
                }
                IconButton {
                    id: ringWithPicture
                    objectName: "startVideoCall"
                    visible: ring.visible
                    enabled: ring.enabled
                    anchors { right: ring.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    drawing: "camera"
                    text: Words.of("call.startVideo")
                    onClicked: ring.inGroup ? groupCallDialog.ask(true) : view.call.call(view.accounts.current, view.messages.conversationKey, true)
                }
                IconButton {
                    id: sealing
                    objectName: "encrypt"
                    // One that is encrypted always says so.
                    visible: view.messages.encrypted || Preferences.encryption && ring.between
                    anchors { right: ring.visible ? ringWithPicture.left : details.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    drawing: "lock"
                    ink: view.messages.encrypted ? Theme.accent : Theme.dim
                    text: Words.of(view.messages.encrypted ? "encryption.on" : "encryption.start")
                    onClicked: view.messages.encrypted ? safetyDialog.active = true : encryptQuestion.active = true
                }
                IconButton {
                    id: translateAll
                    objectName: "translateAll"
                    readonly property int batch: view.messages.batch
                    visible: batch !== MessageModel.NothingForeign
                    anchors { right: sealing.visible ? sealing.left : ringWithPicture.visible ? ringWithPicture.left : details.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    drawing: "globe"
                    ink: batch === MessageModel.Offered ? Theme.dim : Theme.accent
                    text: Words.of(batch === MessageModel.Running ? "chat.translateAll.stop" : batch === MessageModel.Translated ? "chat.translateAll.hide" : "chat.translateAll")
                    onClicked: {
                        if (batch === MessageModel.Running)
                            view.messages.stopTranslating();
                        else if (batch === MessageModel.Translated)
                            view.messages.hideTranslations();
                        else
                            view.messages.translateAll(list.onScreen());
                    }

                    SequentialAnimation on opacity {
                        running: translateAll.batch === MessageModel.Running
                        loops: Animation.Infinite
                        onStopped: translateAll.opacity = 1
                        NumberAnimation { to: 0.4; duration: 600 }
                        NumberAnimation { to: 1; duration: 600 }
                    }
                    // Whoever reads on wants what is there now before what was there.
                    Timer {
                        id: movedOn
                        interval: 200
                        onTriggered: if (translateAll.batch === MessageModel.Running) view.messages.translateAll(list.onScreen())
                    }
                    Connections {
                        target: list
                        enabled: translateAll.batch === MessageModel.Running
                        function onContentYChanged() {
                            movedOn.restart();
                        }
                    }
                }
                IconButton {
                    id: details
                    objectName: "showDetails"
                    anchors { right: seek.left; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    drawing: "info"
                    ink: panel.active ? Theme.accent : Theme.dim
                    text: Words.of("details.title")
                    onClicked: panel.wanted = !panel.wanted
                }
                IconButton {
                    id: seek
                    objectName: "searchHere"
                    anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
                    drawing: "search"
                    text: Words.of("chat.search")
                    onClicked: {
                        rail.section = "chats";
                        search.within = view.messages.conversationKey;
                        search.forceActiveFocus();
                    }
                }
                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: Theme.line
                }
            }
            VoicePlayer {
                id: voicePlayer
                messages: view.messages
                onFailed: trouble => view.voiceTroubled(trouble)
            }
            ReminderModel {
                id: board
                messages: view.messages
                contacts: view.contacts
                onFailed: view.reminderRefused()
            }
            PinModel {
                id: pinBoard
                messages: view.messages
                onFailed: view.pinRefused()
                onBoardWanted: view.showBoard()
            }
            DoubtStrip {
                id: doubts
                anchors { left: parent.left; right: parent.right; top: header.bottom }
                z: 2
                messages: view.messages
                name: view.title
                onCompareChosen: safetyDialog.active = true
            }
            PinStrip {
                id: pinStrip
                anchors { left: parent.left; right: parent.right; top: doubts.bottom }
                z: 2
                pins: pinBoard
            }
            ReminderStrip {
                onChangeChosen: reminder => {
                    reminderDialog.changes = reminder;
                    reminderDialog.active = true;
                }
                id: strip
                anchors { left: parent.left; right: parent.right; top: pinStrip.bottom }
                z: 1
                reminders: board
            }
            LaterModel {
                id: later
                messages: view.messages
            }
            LaterStrip {
                id: laterStrip
                anchors { left: parent.left; right: parent.right; bottom: composer.top }
                z: 1
                later: later
            }
            Loader {
                id: laterDialog
                active: false
                sourceComponent: LaterDialog {
                    reminders: board
                    visible: true
                    onChosen: time => composer.submit(time)
                    onClosed: laterDialog.active = false
                }
            }
            Loader {
                id: reminderDialog
                property var changes
                active: false
                onActiveChanged: if (!active) changes = undefined
                sourceComponent: ReminderDialog {
                    changes: reminderDialog.changes
                    reminders: board
                    visible: true
                    onClosed: reminderDialog.active = false
                }
            }
            MessageList {
                id: list
                anchors { left: parent.left; right: parent.right; top: strip.bottom; bottom: laterStrip.top; bottomMargin: 22 }
                model: view.messages
                contacts: view.contacts
                voices: voicePlayer
                board: view.board
                canSend: composer.ready
                onRetryChosen: localId => view.messages.retry(localId)
                onRevealChosen: (localId, shown) => view.messages.reveal(localId, shown)
                onReplyChosen: localId => composer.answering = view.messages.quoted(localId)
                onReactionChosen: (localId, icon) => view.messages.react(localId, icon)
                onCopyChosen: localId => view.messages.copy([localId])
                onTranslateChosen: localId => view.messages.translate(localId)
                onPartTranslateChosen: (localId, part) => view.messages.translate(localId, part)
                onPartForwardChosen: part => forwardDialog.choose([], part)
                onPinChosen: localId => pinBoard.pin(localId)
                onQuoteChosen: localId => view.messages.openQuoted(localId)
                onRecallChosen: localId => view.messages.recall([localId])
                onHideChosen: localId => hideQuestion.ask([localId])
                onBringBackChosen: localId => view.messages.bringBack([localId])
                onForwardChosen: localId => forwardDialog.choose([localId])
                onSaveChosen: localId => view.messages.saveFile(localId)
                onOpenChosen: localId => view.messages.openSaved(localId)
                onFolderChosen: localId => view.messages.showInFolder(localId)
                canKeep: view.contacts.notesKey !== "" && view.contacts.notesKey !== view.messages.conversationKey
                onKeepChosen: localId => view.messages.forward([localId], [view.contacts.notesKey])
                onBankCardAsked: url => view.messages.loadBankCard(url)
                onWordsCopied: words => view.messages.copyWords(words)
                onLinkChosen: url => view.openLink(url)
                onAccountChosen: (bank, number) => {
                    if (bank === "") {
                        view.messages.copyWords(number);
                        view.toldOf("bankCard.copied");
                    } else {
                        accountDialog.details = view.messages.accountCard(bank, number);
                        accountDialog.active = true;
                    }
                }
                canCall: ring.visible && ring.enabled
                onBoardChosen: view.showBoard()
                onCallChosen: video => view.call.call(view.accounts.current, view.messages.conversationKey, video)
                onPersonChosen: url => {
                    const [page, uid] = url.split("#uid=");
                    if (uid)
                        view.finder.show(uid);
                    else
                        view.openLink(page);
                }
                onSenderChosen: id => view.finder.show(id)
                onPhoneChosen: number => view.finder.find(number)
                onPictureChosen: localId => view.openPicture(view.messages, localId)
                onFileChosen: localId => view.openFile(view.messages, localId)
                onFilmChosen: (localId, url) => view.openFilm(view.messages, localId, url)
                onStopChosen: localId => view.messages.stopSending(localId)
                onCheckChosen: localId => {
                    checkQuestion.localId = localId;
                    checkQuestion.active = true;
                    checkQuestion.item.open();
                }
            }
            // In the room below the list that is always there, so that nothing moves when somebody begins.
            Text {
                objectName: "typing"
                readonly property var names: view.messages.conversationKey.startsWith("d:") && view.messages.typing ? [view.title] : view.messages.writers
                visible: names.length > 0
                anchors { left: list.left; right: list.right; leftMargin: 24; rightMargin: 24; top: list.bottom; topMargin: 2 }
                text: names.length > 2 ? Words.of("chat.typing.many", { count: names.length })
                      : names.includes("") ? Words.of("chat.typing.someone")
                      : Words.of("chat.typing", { name: names.join(", ") })
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.dim
                font.pixelSize: 13
            }
            Text {
                anchors.centerIn: list
                visible: list.count === 0 && !view.messages.loading
                text: Words.of("chat.empty")
                color: Theme.dim
                font.pixelSize: 14
            }
            Skeleton {
                anchors.fill: list
                messages: true
                waiting: list.count === 0 && view.messages.loading
            }
            DropArea {
                id: drop
                anchors.fill: parent
                enabled: composer.ready
                keys: ["text/uri-list"]
                onDropped: drop => view.offerFiles(drop.urls)
            }
            Loader {
                active: drop.containsDrag
                anchors { fill: parent; margins: 12 }
                z: 5
                sourceComponent: Rectangle {
                    radius: 16
                    color: Theme.dark ? "#e0232a33" : "#e0eef5fd"
                    border { width: 2; color: Theme.accent }

                    Text {
                        anchors.centerIn: parent
                        text: Words.of("chat.drop", { name: view.title })
                        textFormat: Text.PlainText
                        color: Theme.accent
                        font { pixelSize: 17; weight: Font.DemiBold }
                    }
                }
            }
            Loader {
                active: list.choosing
                anchors.fill: composer
                z: 2
                sourceComponent: ChoosingBar {
                    chosen: list.chosen
                    recallable: list.recallableIds.length
                    onCopyChosen: {
                        view.messages.copy(list.chosenIds);
                        list.stopChoosing();
                    }
                    onForwardChosen: forwardDialog.choose(list.chosenIds)
                    onRecallChosen: {
                        view.messages.recall(list.recallableIds);
                        list.stopChoosing();
                    }
                    onHideChosen: hideQuestion.ask(list.chosenIds)
                    onFinished: list.stopChoosing()
                }
                onActiveChanged: if (!active) composer.focusInput()
            }
            Loader {
                id: refused
                active: view.finder.blockedHere
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                sourceComponent: BlockedBar {
                    name: view.title
                    busy: view.finder.busy
                    onUnblockChosen: view.finder.act(view.messages.conversationKey.slice(2), People.Unblock)
                }
            }
            Composer {
                id: composer
                objectName: "composer"
                visible: !list.choosing && !refused.active
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                drafts: view.messages
                conversation: view.messages.draftName
                ready: !view.ended && !view.finder.blockedHere
                sealed: view.messages.encrypted
                placeholder: ready ? Words.of("composer.hint", { name: view.title }) : Words.of("composer.signedOut")
                onPicturesWanted: view.chooseFiles(true)
                onScreenTroubled: view.screenTroubled()
                onRecordingTroubled: trouble => view.recordingTroubled(trouble)
                onReminderWanted: reminderDialog.active = true
                grouped: view.messages.conversationKey.startsWith("g:")
                onPollWanted: pollDialog.active = true
                onNoteWanted: noteDialog.write("", "")
                onContactWanted: {
                    contactDialog.active = true;
                    contactDialog.item.open();
                }
                onFilesWanted: view.chooseFiles(false)
                onFilesPasted: urls => view.offerFiles(urls)
                onSubmitted: (text, people, styles, due, page, paths) => {
                    if (paths.length > 0) {
                        // Words under a picture answer nobody, call nobody and have no styles. Then they go on their own.
                        const plain = !composer.answering && styles.length === 0 && !people.some(person => text.includes("@" + person.name));
                        view.messages.sendFiles(paths, plain ? text : "");
                        list.jumpToNewest();
                        if (plain || text.trim() === "")
                            return;
                    }
                    view.messages.send(text, due > 0 ? 0 : composer.answering?.localId ?? 0, people, styles, due, page);
                    if (due === 0)
                        list.jumpToNewest();
                }
                onCopyWanted: if (list.marked !== "") view.messages.copyWords(list.marked)
                onLaterWanted: laterDialog.active = true
            }
        }
    }

    PullEdge {
        objectName: "listEdge"
        visible: sidebar.visible
        side: sidebar
        x: sidebar.x + sidebar.width - width / 2
        height: parent.height
        least: 220
        most: sidebar.most
        onPulled: width => sidebar.pulled = width
        onChosen: width => {
            Preferences.listWidth = width;
            sidebar.pulled = 0;
        }
        onUsualChosen: {
            Preferences.listWidth = 320;
            sidebar.pulled = 0;
        }
    }
    PullEdge {
        objectName: "panelEdge"
        visible: panel.active
        side: panel
        before: true
        x: panel.x - width / 2
        height: parent.height
        least: 260
        most: panel.most
        onPulled: width => panel.pulled = width
        onChosen: width => {
            Preferences.panelWidth = width;
            panel.pulled = 0;
        }
        onUsualChosen: {
            Preferences.panelWidth = 300;
            panel.pulled = 0;
        }
    }
    Loader {
        id: panel
        // Stays open when another conversation is chosen.
        property bool wanted
        readonly property bool beside: active && view.width >= 940
        active: wanted && !view.atSettings && view.chosen
        anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
        property real pulled
        readonly property real most: Math.max(300, Math.min(560, view.width * 0.4))
        width: Math.min(pulled || Preferences.panelWidth, most)
        sourceComponent: DetailsPanel {
            messages: view.messages
            conversations: view.conversations
            groups: view.groups
            board: view.board
            pins: pinBoard
            title: view.title
            face: view.face
            onCloseChosen: panel.wanted = false
            onPersonChosen: id => view.finder.show(id)
            onAddChosen: {
                newGroupDialog.first = [view.messages.conversationKey];
                (isGroup ? addDialog : newGroupDialog).active = true;
            }
            onClearChosen: {
                clearQuestion.key = view.messages.conversationKey;
                clearQuestion.active = true;
            }
            onFileChosen: (shared, localId) => view.openFile(shared, localId)
            onPicturesChosen: (shared, localId) => view.openPicture(shared, localId)
            onFilmChosen: (shared, localId, url) => view.openFilm(shared, localId, url)
            onLinkChosen: url => view.openLink(url)
            onPollWanted: pollDialog.active = true
            onNoteWanted: (note, text) => noteDialog.write(note, text)
            onMessageChosen: localId => view.messages.openAt(view.messages.conversationKey, localId)
            onTextCopied: text => {
                view.messages.copyWords(text);
                view.toldOf("group.linkCopied");
            }
        }
    }
    Loader {
        id: linkQuestion
        property string url
        active: false
        sourceComponent: Question {
            id: doubt
            objectName: "linkQuestion"
            title: Words.of("link.doubt")
            message: Words.of("link.doubt." + view.messages.doubtAbout(linkQuestion.url), { server: view.messages.serverOf(linkQuestion.url) })
            onClosed: linkQuestion.active = false
            Text {
                width: parent.width
                text: linkQuestion.url
                textFormat: Text.PlainText
                wrapMode: Text.WrapAnywhere
                maximumLineCount: 4
                elide: Text.ElideRight
                color: Theme.dim
                font.pixelSize: 13
            }
            buttons: [
                ActionButton {
                    objectName: "openAnyway"
                    text: Words.of("link.doubt.open")
                    onClicked: {
                        const url = linkQuestion.url;
                        doubt.close();
                        Qt.openUrlExternally(url);
                    }
                },
                ActionButton {
                    objectName: "leaveLink"
                    kind: "main"
                    text: Words.of("link.doubt.leave")
                    onClicked: doubt.close()
                }
            ]
        }
    }
    Loader {
        id: accountDialog
        property var details
        active: false
        sourceComponent: AccountDialog {
            details: accountDialog.details
            visible: true
            onCopyChosen: number => {
                view.messages.copyWords(number);
                view.toldOf("bankCard.copied");
            }
            onClosed: accountDialog.active = false
        }
    }
    Loader {
        id: groupCard
        active: false
        sourceComponent: GroupCard {
            groups: view.groups
            messages: view.messages
            title: view.title
            face: view.face
            visible: true
            onPictureChosen: source => view.showPicture(source, "")
            onPersonChosen: id => view.finder.show(id)
            onSharedChosen: (shared, item) => {
                if (item.film)
                    view.openFilm(view.messages, item.localId, item.url);
                else
                    view.openPicture(shared, item.localId);
            }
            onPageChosen: page => view.inPanel(shown => shown.page = page)
            onRenameChosen: view.inPanel(shown => shown.startRenaming())
            onLeaveChosen: view.inPanel(shown => shown.askToLeave())
            onClosed: groupCard.active = false
        }
    }
    Loader {
        id: ownProfile
        active: false
        sourceComponent: OwnProfileDialog {
            onPictureChosen: (source, otherwise) => view.showPicture(source, otherwise)
            messages: view.messages
            visible: true
            onTroubled: key => view.toldOf(key)
            onClosed: ownProfile.active = false
        }
    }
    Loader {
        id: hiddenPinDialog
        property string key
        function choose(conversation) {
            key = conversation;
            active = true;
        }
        active: false
        sourceComponent: HiddenPinDialog {
            conversations: view.conversations
            key: hiddenPinDialog.key
            visible: true
            onClosed: hiddenPinDialog.active = false
        }
    }
    Loader {
        id: pollDialog
        active: false
        sourceComponent: PollDialog {
            board: view.board
            visible: true
            onClosed: pollDialog.active = false
        }
    }
    Loader {
        id: noteDialog
        property string note
        property string text
        function write(id, words) {
            note = id;
            text = words;
            active = true;
        }
        active: false
        sourceComponent: NoteDialog {
            board: view.board
            note: noteDialog.note
            text: noteDialog.text
            visible: true
            onClosed: noteDialog.active = false
        }
    }
    Loader {
        id: shareDialog
        property string person
        active: false
        sourceComponent: RecipientDialog {
            conversations: view.conversations
            contacts: view.contacts
            title: Words.of("person.share")
            confirm: Words.of("app.send")
            visible: true
            onDecided: keys => view.finder.share(shareDialog.person, keys)
            onClosed: shareDialog.active = false
        }
    }
    Loader {
        id: addDialog
        active: false
        sourceComponent: RecipientDialog {
            contacts: view.contacts
            conversations: null
            peopleOnly: true
            without: view.groups.members.map(member => "d:" + member.id).concat(view.contacts.notesKey)
            title: Words.of("group.add")
            confirm: Words.of("group.add.confirm")
            visible: true
            onDecided: keys => view.groups.act(Groups.Add, keys)
            onClosed: addDialog.active = false
        }
    }
    Loader {
        id: groupCallDialog
        property bool shows
        function ask(shows) {
            groupCallDialog.shows = shows;
            active = true;
        }
        active: false
        sourceComponent: RecipientDialog {
            contacts: null
            conversations: null
            members: view.groups.members
            without: [view.accounts.ownKey]
            most: 4
            title: Words.of("call.group.choose")
            confirm: Words.of("call.start")
            visible: true
            onDecided: keys => view.call.callGroup(view.accounts.current, view.groups.key, keys, groupCallDialog.shows)
            onClosed: groupCallDialog.active = false
        }
    }
    Loader {
        id: newGroupDialog
        property var first: []
        active: false
        sourceComponent: RecipientDialog {
            contacts: view.contacts
            conversations: null
            peopleOnly: true
            without: [view.contacts.notesKey]
            first: newGroupDialog.first
            nameHint: Words.of("group.name")
            title: Words.of("group.new")
            confirm: Words.of("group.create")
            visible: true
            onDecided: (keys, name) => view.groups.create(name, keys)
            onClosed: newGroupDialog.active = false
        }
    }
    Loader {
        active: view.groups.offered.id !== undefined
        sourceComponent: Question {
            id: offer
            readonly property var group: view.groups.offered
            title: Words.of("group.join.title", { name: group.name ?? "" })
            message: Words.of("group.join.members", { count: group.total ?? 0 }) + (group.waits ? "\n" + Words.of("group.join.waits") : "")
            visible: true
            onClosed: view.groups.forgetOffer()
            buttons: [
                ActionButton {
                    text: Words.of("app.cancel")
                    onClicked: offer.close()
                },
                ActionButton {
                    objectName: "joinGroup"
                    kind: "main"
                    enabled: !view.groups.busy
                    text: Words.of("group.join")
                    onClicked: view.groups.join()
                }
            ]
        }
    }
    // Created when asked and gone when answered.
    Loader {
        id: checkQuestion
        property var localId
        active: false
        sourceComponent: Question {
            id: check
            title: Words.of("sendAgain.title")
            message: Words.of("sendAgain.message")
            onClosed: checkQuestion.active = false
            buttons: [
                ActionButton {
                    text: Words.of("sendAgain.later")
                    onClicked: check.close()
                },
                ActionButton {
                    objectName: "sendAnyway"
                    kind: "main"
                    text: Words.of("sendAgain.confirm")
                    onClicked: {
                        view.messages.retry(checkQuestion.localId);
                        check.close();
                    }
                }
            ]
        }
    }
    Loader {
        id: pdfViewer
        property var list: null
        property var localId
        property var file: ({})
        active: false
        sourceComponent: PdfViewer {
            keeper: view.messages
            localId: pdfViewer.localId
            url: pdfViewer.file.url
            name: pdfViewer.file.name
            visible: true
            onClosed: pdfViewer.active = false
            onSaveChosen: pdfViewer.list.saveFile(pdfViewer.localId)
            onTextSaved: path => view.messages.fileSaved(path)
            onTextFailed: why => view.toldOf(why)
        }
    }
    Loader {
        id: filmViewer
        property var list: null
        property var localId
        property string url
        active: false
        sourceComponent: FilmViewer {
            messages: view.messages
            url: filmViewer.url
            localId: filmViewer.localId
            visible: true
            onClosed: filmViewer.active = false
            onSaveChosen: filmViewer.list.saveFile(filmViewer.localId)
        }
    }
    Loader {
        id: viewer
        property var list: null
        property var pictures: []
        property int start
        active: false
        sourceComponent: PictureViewer {
            keeper: view.messages
            pictures: viewer.pictures
            current: viewer.start
            visible: true
            onClosed: viewer.active = false
            onSaveChosen: localId => {
                if (viewer.list)
                    viewer.list.saveFile(localId);
                else
                    view.messages.savePicture(viewer.item.shown);
            }
        }
    }
    Connections {
        target: view.messages
        function onConversationKeyChanged() {
            groupCard.active = false;
            list.stopChoosing();
        }
    }
    Loader {
        id: chooser
        property bool picturesOnly
        active: false
        sourceComponent: FileDialog {
            title: chooser.picturesOnly ? Words.of("files.choosePictures") : Words.of("files.chooseFiles")
            fileMode: FileDialog.OpenFiles
            nameFilters: chooser.picturesOnly ? [Words.of("files.pictures") + " (*.jpg *.jpeg *.png *.webp)"] : []
            onAccepted: {
                view.offerFiles(selectedFiles);
                chooser.active = false;
            }
            onRejected: chooser.active = false
        }
    }
    Loader {
        id: forwardDialog
        property var localIds: []
        // Of one message, instead of whole ones.
        property string part
        function choose(ids, words = "") {
            localIds = ids;
            part = words;
            active = true;
            item.open();
        }
        active: false
        sourceComponent: RecipientDialog {
            conversations: view.conversations
            contacts: view.contacts
            title: Words.of("forward.title")
            confirm: Words.of("app.send")
            onDecided: keys => {
                if (forwardDialog.part !== "")
                    view.messages.forwardWords(forwardDialog.part, keys);
                else
                    view.messages.forward(forwardDialog.localIds, keys);
                list.stopChoosing();
            }
            onClosed: forwardDialog.active = false
        }
    }
    Loader {
        id: contactDialog
        active: false
        sourceComponent: RecipientDialog {
            conversations: view.conversations
            contacts: view.contacts
            peopleOnly: true
            title: Words.of("contact.title")
            confirm: Words.of("app.send")
            onDecided: keys => {
                view.messages.sendContacts(keys);
                list.jumpToNewest();
            }
            onClosed: contactDialog.active = false
        }
    }
    Loader {
        id: labelsDialog
        active: false
        sourceComponent: LabelsDialog {
            conversations: view.conversations
            visible: true
            onClosed: labelsDialog.active = false
        }
    }
    Loader {
        id: safetyDialog
        active: false
        sourceComponent: SafetyDialog {
            messages: view.messages
            name: view.title
            visible: true
            onClosed: safetyDialog.active = false
        }
    }
    Loader {
        id: encryptQuestion
        active: false
        sourceComponent: Question {
            id: encrypting
            title: Words.of("encryption.title", { name: view.title })
            message: Words.of("encryption.message")
            visible: true
            onClosed: encryptQuestion.active = false
            buttons: [
                ActionButton {
                    text: Words.of("app.cancel")
                    onClicked: encrypting.close()
                },
                ActionButton {
                    objectName: "encryptNow"
                    kind: "main"
                    text: Words.of("encryption.start")
                    onClicked: {
                        view.messages.encrypt();
                        encrypting.close();
                    }
                }
            ]
        }
    }
    Loader {
        id: clearQuestion
        property string key
        active: false
        sourceComponent: Question {
            id: clearing
            title: Words.of("clear.title", { name: view.conversations.titleOf(clearQuestion.key) || Theme.unnamed })
            message: Words.of("clear.message")
            visible: true
            onClosed: clearQuestion.active = false
            buttons: [
                ActionButton {
                    text: Words.of("app.cancel")
                    onClicked: clearing.close()
                },
                ActionButton {
                    objectName: "confirmClear"
                    kind: "danger"
                    text: Words.of("app.delete")
                    onClicked: {
                        view.conversations.clear(clearQuestion.key);
                        clearing.close();
                    }
                }
            ]
        }
    }
    Loader {
        id: hideQuestion
        property var localIds: []
        function ask(ids) {
            localIds = ids;
            active = true;
            item.open();
        }
        active: false
        sourceComponent: Question {
            id: hiding
            title: hideQuestion.localIds.length > 1 ? Words.of("hide.titleSeveral", { count: hideQuestion.localIds.length }) : Words.of("hide.title")
            message: Words.of(hideQuestion.localIds.length > 1 ? "hide.messageSeveral" : "hide.message")
            onClosed: hideQuestion.active = false
            buttons: [
                ActionButton {
                    text: Words.of("app.cancel")
                    onClicked: hiding.close()
                },
                ActionButton {
                    objectName: "confirmHide"
                    kind: "danger"
                    text: Words.of("app.delete")
                    onClicked: {
                        view.messages.hide(hideQuestion.localIds);
                        list.stopChoosing();
                        hiding.close();
                    }
                }
            ]
        }
    }
    Loader {
        id: signOutQuestion
        active: false
        sourceComponent: Question {
            id: signOut
            title: Words.of(view.ended ? "signOut.deleteTitle" : "signOut.title", { name: view.accounts.name || Theme.unnamed })
            message: view.ended ? Words.of("signOut.deleteMessage")
                                    : Words.of("signOut.message")
            onClosed: signOutQuestion.active = false
            buttons: [
                ActionButton {
                    text: Words.of("app.cancel")
                    onClicked: signOut.close()
                },
                ActionButton {
                    objectName: "confirmSignOut"
                    kind: "danger"
                    text: view.ended ? Words.of("app.delete") : deleteToo.checked ? Words.of("signOut.confirmBoth") : Words.of("signOut.confirm")
                    onClicked: {
                        const wholly = view.ended || deleteToo.checked;
                        signOut.close();
                        if (wholly) {
                            view.accounts.deleteData();
                        } else {
                            view.accounts.signOut();
                            view.signedOutHere();
                        }
                    }
                }
            ]

            TickBox {
                id: deleteToo
                visible: !view.ended
                height: visible ? implicitHeight : 0
                text: Words.of("signOut.deleteToo")
            }
        }
    }
}
