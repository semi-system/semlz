import QtQuick
import QtQuick.Controls.Basic

// Row 0 is the newest message and sits at the bottom.
ListView {
    id: list
    objectName: "messageList"

    // The same order as in MessageRow.
    enum State { Sending, Sent, Failed, Uncertain }
    // Tells who is a friend.
    property ContactModel contacts: null
    // Whether trying again can work at the moment.
    // Without one, voice messages are only shown.
    property VoicePlayer voices: null
    property bool canSend: true
    // Without one, polls only show their question.
    property Board board: null
    signal retryChosen(var localId)
    signal checkChosen(var localId)
    signal revealChosen(var localId, bool shown)
    signal replyChosen(var localId)
    signal reactionChosen(var localId, string icon)
    signal copyChosen(var localId)
    signal translateChosen(var localId)
    signal pinChosen(var localId)
    signal quoteChosen(var localId)
    signal forwardChosen(var localId)
    signal saveChosen(var localId)
    signal openChosen(var localId)
    signal folderChosen(var localId)
    // Whether something can be put among our own notes, which are elsewhere.
    property bool canKeep: false
    signal keepChosen(var localId)
    signal recallChosen(var localId)
    signal hideChosen(var localId)
    signal bringBackChosen(var localId)
    signal linkChosen(string url)
    // `bank` is its number between banks, or empty if it is not certain.
    signal accountChosen(string bank, string number)
    // Whoever has this number is to be shown.
    signal phoneChosen(string number)
    signal bankCardAsked(string url)
    signal wordsCopied(string words)
    // The address ends with `#uid=` and the id.
    signal personChosen(string url)
    signal senderChosen(string id)
    signal pictureChosen(var localId)
    signal fileChosen(var localId)
    signal filmChosen(var localId, string url)
    signal stopChosen(var localId)
    // Whether whoever this is with can be called now.
    property bool canCall: false
    signal callChosen(bool video)
    // What belongs to everyone here, such as reminders.
    signal boardChosen()

    signal partForwardChosen(string part)
    signal partTranslateChosen(var localId, string part)

    // The message in which a part is marked, and that part.
    property var markedId
    property string marked
    function unmark() {
        markedId = undefined;
        marked = "";
    }
    PointHandler {
        acceptedButtons: Qt.LeftButton
        onActiveChanged: if (active) list.unmark()
    }

    // Several messages are being chosen, instead of using them one by one.
    property bool choosing: false
    // Each with `row`, the `ids` in it, and what can be done: `words`, `forwardable`, `hideable`.
    property var chosen: []
    // Those that can be taken back. One of them may have been recalled since it was chosen.
    property int changes: 0
    // Whatever is new in the rows counts.
    readonly property var recallableIds: choosing && changes >= 0 ? model.recallable(chosenIds) : []
    readonly property var chosenIds: chosen.reduce((ids, entry) => ids.concat(entry.ids), [])
    function choose(entry) {
        const others = chosen.filter(known => known.row !== entry.row);
        chosen = others.length < chosen.length ? others : chosen.concat([entry]);
    }
    function stopChoosing() {
        choosing = false;
        chosen = [];
    }

    // The messages that can be seen, the newest first.
    function onScreen() {
        const ids = [];
        for (let y = contentY + height - 1; y >= contentY;) {
            const item = itemAt(1, y);
            if (item)
                ids.push(item.localId);
            y = item ? item.y - 1 : y - 10;
        }
        return ids;
    }

    readonly property real toOldest: contentY - originY
    readonly property real toNewest: originY + contentHeight - contentY - height
    property bool stay: true // at the newest message, during an update
    property bool jumping: false
    // The message that was looked for. It is marked for a moment.
    property var sought
    // A row in the middle of the screen during an update, and where it was.
    property var anchorId
    property real anchorY

    verticalLayoutDirection: ListView.BottomToTop
    clip: true
    reuseItems: true
    boundsBehavior: Flickable.StopAtBounds
    RowBar { objectName: "messageBar"; view: list }

    // Keeps at least a screenful loaded beyond both edges.
    function loadAtEdges() {
        if (toOldest < height)
            model?.loadOlder();
        if (toNewest < height)
            model?.loadNewer();
    }
    function returnToAnchor() {
        const item = itemAtIndex(model.rowOf(anchorId));
        const moved = item ? item.y - contentY - anchorY : 0;
        if (Math.abs(moved) > 0.5)
            contentY += moved;
    }
    Timer {
        id: found
        interval: 2500
        onTriggered: list.sought = undefined
    }
    function jumpToNewest() {

        jumping = model.showNewest();
        if (!jumping)
            positionViewAtBeginning();
    }
    onToOldestChanged: loadAtEdges()
    onToNewestChanged: loadAtEdges()
    Connections {
        target: list.model
        function onArrived(localId) {
            list.stay = false;
            list.anchorId = undefined;
            list.forceLayout();
            list.positionViewAtIndex(list.model.rowOf(localId), ListView.Center);
            list.sought = localId;
            found.restart();
        }
        // An edge reached during a load was ignored, so look again.
        function onLoadingChanged() {
            Qt.callLater(list.loadAtEdges);
            if (!list.model.loading)
                list.jumping = false;
        }
        // Row heights are estimates until the rows are created, so the view alone may stop short
        // of the newest message. And rows below the reader may change their height.
        function onAboutToUpdate() {
            list.stay = list.jumping || list.toNewest < 1;
            const middle = list.contentY + list.height / 2;
            const item = list.stay ? null : list.itemAt(1, middle) ?? list.itemAt(1, middle + 60);
            list.anchorId = item?.localId;
            list.anchorY = item ? item.y - list.contentY : 0;
        }
        function onUpdated() {
            if (list.choosing)
                ++list.changes;
            list.jumping = false;
            // At once: done later, it would undo a move the person makes in between.
            list.forceLayout();
            if (list.stay)
                list.positionViewAtBeginning();
            else if (list.anchorId !== undefined)
                list.returnToAnchor();
        }
    }

    delegate: Item {
        id: row

        required property var localId
        required property string body
        required property string senderName
        required property string senderAvatar
        required property string senderId
        required property string poll
        required property string time
        required property string day
        required property bool outgoing
        required property bool supported
        required property bool firstInGroup
        required property bool lastInGroup
        required property int messageState
        required property bool recalled
        // By us, here. Then it counts as recalled, too.
        required property bool removed
        // It goes away by itself.
        required property bool passing
        required property bool revealed
        required property bool revealable
        required property int kind
        required property string attachmentName
        required property string attachmentDetail
        required property string url
        required property string voiceWords
        required property string face
        required property var moment
        // Undefined while it is on its way, and empty if it could not be read.
        required property var bankCard
        required property string quoteName
        required property string quoteText
        required property var pictures
        required property var reactions
        required property real progress
        required property bool onServer
        required property bool answerable
        required property bool forwardable
        required property int reached
        required property var seenBy
        required property string styled
        required property bool saved
        required property string translated
        required property bool translatable
        readonly property bool hidden: recalled && !revealed
        readonly property bool settled: messageState === MessageList.Sent
        readonly property bool troubled: messageState === MessageList.Failed || messageState === MessageList.Uncertain
        readonly property real start: day ? 40 : 0
        readonly property bool hasCard: !hidden && [MessageModel.File, MessageModel.Link, MessageModel.Contact, MessageModel.Location].includes(kind)
        readonly property bool hasVoice: !hidden && kind === MessageModel.Voice && list.voices !== null
        // What happened to all of us stands in the middle, and nobody's picture beside it.
        readonly property bool central: !hidden && [MessageModel.Reminder, MessageModel.Poll, MessageModel.Notice, MessageModel.Drawn].includes(kind)
        readonly property var lines: central ? body.split("\n").filter(line => line.trim() !== "") : []
        readonly property bool isDue: kind === MessageModel.Drawn && attachmentName === "reminder"
        readonly property bool hasBanner: central && (kind === MessageModel.Reminder || kind === MessageModel.Drawn || kind === MessageModel.Notice && lines.length > 1)
        // A few words alone, such as that somebody has removed a reminder.
        readonly property bool isRemark: central && kind === MessageModel.Notice && !hasBanner
        readonly property bool hasCall: !hidden && kind === MessageModel.Call
        readonly property bool hasPoll: !hidden && kind === MessageModel.Poll
        readonly property bool hasBankCard: !hidden && kind === MessageModel.BankCard
        readonly property bool hasPictures: !hidden && pictures.length > 0
        // Pictures alone need no bubble around them.
        readonly property bool bare: (hasPictures || hasBankCard) && body === "" && quoteText === ""
        readonly property real side: bare ? 0 : 14
        readonly property real edge: bare ? 0 : isRemark ? 5 : 9
        readonly property real below: reactions.length > 0 ? 14 : 0

        readonly property bool chosen: list.choosing && list.chosen.some(entry => entry.row === localId)
        // Makes room for the mark beside what others wrote.
        readonly property real inset: list.choosing ? 36 : 0

        function choose() {
            const parts = pictures.map(picture => picture.localId).filter(id => id !== undefined);
            list.choose({
                row: localId, ids: parts.length > 0 ? parts : [localId], words: body !== "" && !hidden && supported, forwardable: forwardable,
                hideable: messageState !== MessageList.Sending && !removed
            });
        }
        function openMenu(x, y, part) {
            // Of an album, only the picture that was pointed at.
            const target = part ?? localId;
            menu.message = {
                part: list.markedId === localId ? list.marked : "",
                localId: target, row: localId, outgoing: outgoing, onServer: onServer, answerable: answerable, forwardable: forwardable, recalled: recalled, removed: removed,
                savable: !hidden && messageState !== MessageList.Sending && [MessageModel.File, MessageModel.Photo, MessageModel.Video, MessageModel.Gif, MessageModel.Voice].includes(kind),
                isFile: kind === MessageModel.File, isPicture: kind === MessageModel.Photo, keepable: list.canKeep,
                translatable: translatable, translated: translated !== "",
                sending: messageState === MessageList.Sending, words: body !== "" && !hidden && supported,
                mine: reactions.filter(reaction => reaction.mine).map(reaction => reaction.icon)
            };
            menu.place = mapToItem(list, x, y);
            menu.active = false;
            menu.active = true;
        }

        ListView.onPooled: if (list.markedId === localId) list.unmark()
        width: ListView.view.width
        height: foot.visible ? foot.y + foot.height : bubble.y + bubble.height + below

        // Lies over everything else in the row, so that nothing is opened by accident.
        Loader {
            active: list.choosing
            anchors.fill: parent
            z: 3
            sourceComponent: MouseArea {
                objectName: "choose"
                // The menu of one message would act on that one alone.
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                enabled: row.messageState !== MessageList.Sending
                cursorShape: Qt.PointingHandCursor
                onClicked: row.choose()

                Rectangle {
                    anchors { fill: parent; leftMargin: 6; rightMargin: 6; topMargin: row.start }
                    radius: 10
                    color: Theme.accent
                    opacity: row.chosen ? 0.14 : 0
                }
                Rectangle {
                    x: 16
                    y: bubble.y + (bubble.height - height) / 2
                    width: 22
                    height: 22
                    radius: 11
                    color: row.chosen ? Theme.accent : "transparent"
                    border { width: row.chosen ? 0 : 1.5; color: Theme.dim }

                    Icon {
                        anchors.centerIn: parent
                        visible: row.chosen
                        name: "tick"
                        size: 16
                        color: Theme.accentText
                    }
                }
            }
        }

        Rectangle {
            visible: row.day !== ""
            anchors.horizontalCenter: parent.horizontalCenter
            y: 10
            width: dayText.implicitWidth + 22
            height: 24
            radius: 12
            color: Theme.field

            Text {
                id: dayText
                anchors.centerIn: parent
                text: row.day
                textFormat: Text.PlainText
                color: Theme.dim
                font.pixelSize: 12
            }
        }
        Text {
            id: sender
            visible: !row.outgoing && !row.central && row.firstInGroup && row.senderName !== ""
            x: 66 + row.inset
            y: row.start + 10
            width: Math.min(implicitWidth, bubble.room)
            text: row.senderName
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
        Avatar {
            visible: !row.outgoing && !row.central && row.lastInGroup
            x: 20 + row.inset
            y: bubble.y + bubble.height - height
            width: 32
            height: 32
            name: row.senderName || Theme.unnamed
            source: row.senderAvatar
            HoverHandler { cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: list.senderChosen(row.senderId) }
        }
        Rectangle {
            id: bubble

            readonly property real room: Math.min(row.width * 0.72, 560) - 28
            readonly property bool menuFor: (menu.active && menu.message.row === row.localId) || list.sought === row.localId

            x: row.central ? (row.width - width) / 2 : row.outgoing ? row.width - width - 20 : 62 + row.inset
            y: sender.visible ? sender.y + sender.height + 4 : row.start + (row.firstInGroup ? 10 : row.central ? 6 : 3)
            width: Math.min(Math.max(bodyText.visible ? bodyText.implicitWidth : 0, translation.item?.implicitWidth ?? 0, quote.item?.implicitWidth ?? 0, card.item?.implicitWidth ?? 0, picture.item?.implicitWidth ?? 0), room) + row.side * 2
            height: (card.active ? card.y + card.height : bodyText.visible ? bodyText.y + bodyText.height : picture.y + picture.height) + (translation.active ? translation.height + 10 : 0) + row.edge
            radius: row.isRemark ? 13 : 16
            color: row.hidden || row.bare ? "transparent" : row.isRemark ? Theme.field : row.central ? Theme.incoming : row.outgoing ? Theme.outgoing : Theme.incoming
            border { width: (row.recalled && !row.bare) || menuFor ? 1 : 0; color: menuFor ? Theme.accent : Theme.line }
            opacity: row.messageState === MessageList.Sending && row.progress < 0 ? 0.65 : 1

            Loader {
                id: quote
                active: row.quoteText !== "" && !row.hidden
                x: 14
                y: 9
                height: active ? 44 : 0
                sourceComponent: Item {
                    objectName: "quote"
                    implicitWidth: Math.min(bubble.room, 12 + Math.max(quoteName.implicitWidth, quoteText.implicitWidth))

                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: list.quoteChosen(row.localId) }

                    Rectangle {
                        width: 3
                        height: 36
                        radius: 1.5
                        color: Theme.accent
                    }
                    Text {
                        id: quoteName
                        x: 12
                        width: bubble.width - 40
                        text: row.quoteName || Theme.unnamed
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.text
                        font { pixelSize: 13; weight: Font.DemiBold }
                    }
                    Text {
                        id: quoteText
                        x: 12
                        y: 18
                        width: bubble.width - 40
                        text: row.quoteText
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.dim
                        font.pixelSize: 13
                    }
                }
            }
            Loader {
                id: picture
                active: row.hasPictures
                x: row.side
                y: row.edge + quote.height
                height: item?.implicitHeight ?? 0
                sourceComponent: PictureGrid {
                    pictures: row.pictures
                    room: bubble.room
                    sticker: row.kind === MessageModel.Sticker
                    video: row.kind === MessageModel.Video || row.kind === MessageModel.Gif && !moving
                    // What a stranger sends only plays once it is clicked: reading it is where a harmful file would do harm.
                    moving: row.kind === MessageModel.Gif && (row.outgoing || (list.contacts?.nameOf("d:" + row.senderId) ?? "") !== "") ? row.url : ""
                    messages: list.model
                    duration: row.attachmentDetail
                    progress: row.progress
                    onStopChosen: row.pictures.forEach(picture => list.stopChosen(picture.localId))
                    onOpened: localId => row.kind === MessageModel.Photo ? list.pictureChosen(localId) : list.filmChosen(localId, row.url)
                    onMenuAsked: (localId, x, y) => row.openMenu(bubble.x + picture.x + x, bubble.y + picture.y + y, localId)
                }
            }
            Loader {
                id: card
                active: row.hasCard || row.hasVoice || row.hasBanner || row.hasCall || row.hasBankCard || row.hasPoll
                x: row.side
                y: row.edge + quote.height + (row.kind === MessageModel.Link ? bodyText.height + 8 : 0)
                height: item?.implicitHeight ?? 0
                sourceComponent: row.hasVoice ? voiceCard : row.hasBankCard ? bankCard : row.hasPoll ? pollCard : row.hasBanner ? bannerCard : row.hasCall ? callCard : fileCard
            }
            Component {
                id: bannerCard
                BannerCard {
                    readonly property bool isReminder: row.kind === MessageModel.Reminder || row.isDue
                    emoji: isReminder ? "\u23f0" : row.kind === MessageModel.Drawn && row.attachmentName === "bill" ? "\ud83d\udcb8" : ""
                    icon: row.kind === MessageModel.Drawn ? "phone" : "bell"
                    title: row.kind === MessageModel.Reminder ? Words.of("reminder.named", { title: row.attachmentName }) : row.lines[0] ?? ""
                    detail: row.kind === MessageModel.Reminder ? row.moment.when ?? "" : row.lines.slice(1).join("\n")
                    action: isReminder ? Words.of("message.details") : ""
                    room: bubble.room
                    onActionChosen: list.boardChosen()
                }
            }
            Component {
                id: pollCard
                PollCard {
                    board: list.board
                    poll: row.poll
                    question: row.attachmentName
                    ready: list.canSend
                    room: bubble.room
                }
            }
            Component {
                id: voiceCard
                VoiceCard {
                    voices: list.voices
                    localId: row.localId
                    url: row.url
                    length: row.attachmentDetail
                    words: row.voiceWords
                    ready: list.canSend && row.onServer
                    room: bubble.room
                    width: bubble.width - 28
                }
            }
            Component {
                id: bankCard
                BankCard {
                    details: row.bankCard?.number ? row.bankCard : undefined
                    failed: row.bankCard !== undefined && !row.bankCard.number
                    room: bubble.room
                    onCopyChosen: number => list.wordsCopied(number)
                    onRetryChosen: list.bankCardAsked(row.url)
                    Component.onCompleted: list.bankCardAsked(row.url)
                }
            }
            Component {
                id: callCard
                CallCard {
                    title: row.attachmentName
                    detail: row.attachmentDetail
                    video: row.moment.video ?? false
                    missed: row.moment.missed ?? false
                    canCall: list.canCall && !list.choosing
                    room: bubble.room
                    width: bubble.width - 28
                    onCallChosen: list.callChosen(video)
                }
            }
            Component {
                id: fileCard
                FileCard {
                    icon: ({ [MessageModel.Link]: "link", [MessageModel.Location]: "place" })[row.kind] ?? "file"
                    person: row.kind === MessageModel.Contact
                    face: row.face
                    picture: row.kind === MessageModel.Link ? row.face : ""
                    title: row.attachmentName || row.attachmentDetail
                    detail: row.attachmentName ? row.attachmentDetail : ""
                    room: bubble.room
                    width: bubble.width - 28

                    progress: row.progress
                    onStopChosen: list.stopChosen(row.localId)
                    keepable: row.kind === MessageModel.File && row.settled && !list.choosing
                    saved: row.saved
                    onSaveChosen: list.saveChosen(row.localId)
                    onFolderChosen: list.folderChosen(row.localId)

                    TapHandler {
                        enabled: row.progress < 0
                        onTapped: {
                            if (row.kind === MessageModel.Contact)
                                list.personChosen(row.url);
                            else if (row.kind === MessageModel.Link || row.kind === MessageModel.Location)
                                list.linkChosen(row.url);
                            else
                                list.fileChosen(row.localId);
                        }
                    }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
            }
            Loader {
                id: translation
                active: row.translated !== "" && !row.hidden
                x: 14
                y: bubble.height - row.edge - height
                width: bubble.room // As with the words above it, the bubble follows from it.
                height: item?.implicitHeight ?? 0
                sourceComponent: Text {
                    objectName: "translated"
                    text: row.translated
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: Theme.text
                    font { pixelSize: Preferences.textSize; italic: true }

                    Rectangle {
                        y: -6
                        width: bubble.width - 28
                        height: 1
                        color: Theme.line
                    }
                }
            }
            Text {
                id: bodyText
                objectName: "words"
                visible: text !== "" && !row.hasBanner
                opacity: marks.active ? 0 : 1
                x: 14
                y: row.edge + quote.height + (picture.active ? picture.height + 8 : 0)
                width: row.isRemark ? Math.min(implicitWidth, bubble.room) : bubble.room
                text: row.styled || row.body
                textFormat: row.styled ? Text.StyledText : Text.PlainText
                linkColor: Theme.accent
                onLinkActivated: url => {
                    const [kind, bank, number] = url.split(":");
                    if (kind === "person")
                        list.senderChosen(bank);
                    else if (kind === "bank")
                        list.accountChosen(bank, number);
                    else if (kind === "phone")
                        phoneMenu.offer(bank, row.mapToItem(list, over.point.position));
                    else
                        list.linkChosen(url);
                }
                wrapMode: Text.Wrap
                horizontalAlignment: row.isRemark ? Text.AlignHCenter : Text.AlignLeft
                color: row.supported && !row.hidden && !row.isRemark ? Theme.text : Theme.dim
                font { pixelSize: row.isRemark ? 13 : Preferences.textSize; italic: !row.supported || row.hidden }
            }
            // Text cannot be marked, and what can be is too heavy for every row. So it only takes its place meanwhile.
            Loader {
                id: marks
                active: list.markedId !== undefined && list.markedId === row.localId && marker.enabled
                anchors.fill: bodyText
                sourceComponent: TextEdit {
                    objectName: "marks"
                    readOnly: true
                    activeFocusOnPress: false
                    // shortcut: pictures of faces turn into their signs while something is marked, because a picture cannot be copied.
                    readonly property bool plain: row.styled === "" || row.styled.includes("<img")
                    readonly property string link: "<a style='color:" + Theme.accent + "' "
                    text: plain ? row.body : row.styled.replace(/<a /g, link)
                    textFormat: plain ? TextEdit.PlainText : TextEdit.RichText
                    wrapMode: TextEdit.Wrap
                    color: bodyText.color
                    selectionColor: Theme.accent
                    selectedTextColor: Theme.accentText
                    font: bodyText.font
                    onSelectedTextChanged: list.marked = selectedText
                }
            }
            MouseArea {
                id: marker
                objectName: "marker"
                property point start
                property bool moved: false
                function reach(mouse) {
                    list.markedId = row.localId;
                    marks.item.select(marks.item.positionAt(start.x, start.y), marks.item.positionAt(mouse.x, mouse.y));
                }

                enabled: bodyText.visible && row.body !== "" && row.supported && !row.hidden && !row.central && !list.choosing
                anchors { left: bodyText.left; top: bodyText.top; bottom: bodyText.bottom }
                width: Math.min(bodyText.width, bodyText.contentWidth)
                cursorShape: bodyText.hoveredLink ? Qt.PointingHandCursor : Qt.IBeamCursor
                preventStealing: true
                onPressed: mouse => {
                    // A finger moves the list.
                    mouse.accepted = mouse.source === Qt.MouseEventNotSynthesized;
                    list.unmark();
                    start = Qt.point(mouse.x, mouse.y);
                    moved = false;
                }
                onPositionChanged: mouse => {
                    moved = moved || Math.hypot(mouse.x - start.x, mouse.y - start.y) > 4;
                    if (moved)
                        reach(mouse);
                }
                onReleased: if (list.marked === "") list.unmark()
                onClicked: mouse => {
                    const url = moved ? "" : bodyText.linkAt(mouse.x, mouse.y);
                    if (url)
                        bodyText.linkActivated(url);
                }
                onDoubleClicked: mouse => {
                    reach(mouse);
                    marks.item.selectWord();
                }
            }
        }
        Loader {
            active: row.reactions.length > 0
            x: row.outgoing ? bubble.x + 10 : bubble.x + bubble.width - width - 10
            y: bubble.y + bubble.height - 10
            sourceComponent: ReactionPill {
                reactions: row.reactions
                onChosen: row.openMenu(bubble.x + bubble.width / 2, bubble.y + bubble.height)
            }
        }
        HoverHandler {
            id: over
            enabled: !list.moving
            cursorShape: bodyText.hoveredLink ? Qt.PointingHandCursor : Qt.ArrowCursor
        }
        TapHandler {
            acceptedButtons: Qt.RightButton
            enabled: !list.choosing
            onTapped: point => row.openMenu(point.position.x, point.position.y)
        }
        Loader {
            active: !list.choosing && (over.hovered || bubble.menuFor)
            x: row.outgoing && !row.central ? bubble.x - 38 : bubble.x + bubble.width + 8
            y: bubble.y + (bubble.height - 30) / 2
            sourceComponent: AbstractButton {
                id: more
                objectName: "more"
                width: 30
                height: 30
                text: Words.of("message.options")
                onPressed: turn.press()
                onClicked: if (turn.opens() || menu.message.row !== row.localId) row.openMenu(row.outgoing && !row.central ? bubble.x : bubble.x + bubble.width, bubble.y + bubble.height)
                background: Rectangle {
                    radius: 15
                    color: more.hovered || more.visualFocus ? Theme.hover : "transparent"
                }
                Icon {
                    anchors.centerIn: parent
                    name: "more"
                    size: 18
                }
            }
        }
        Item {
            id: foot
            visible: row.lastInGroup || !row.settled || row.recalled
            y: bubble.y + bubble.height + 4 + row.below
            width: row.width
            height: 18

            Text {
                id: footText
                objectName: "foot"
                visible: !row.troubled
                x: row.central ? (foot.width - width) / 2 : row.outgoing ? foot.width - width - 24 : 66 + row.inset
                text: row.central && row.settled ? row.time : row.revealed ? row.time + "  " + Words.of("message.recalled") : row.recalled ? row.time
                      : row.messageState === MessageList.Sending ? row.progress >= 0 ? Words.of("message.sendingPart", { percent: Math.round(row.progress * 100) }) : Words.of("message.sending") : row.outgoing ? row.time + ["  ✓ ", "  ✓✓ ", "  ✓✓ "][row.reached] + (row.seenBy.length > 0 ? Words.of("message.seenBy", { count: row.seenBy.length }) : Words.of(["message.sent", "message.received", "message.seen"][row.reached])) : row.time
                textFormat: Text.PlainText
                color: Theme.dim
                font.pixelSize: 12

                HoverHandler { enabled: row.seenBy.length > 0; cursorShape: Qt.PointingHandCursor }
                TapHandler {
                    enabled: row.seenBy.length > 0
                    margin: 6
                    onTapped: {
                        const place = footText.mapToItem(list, footText.width, 0);
                        seen.people = row.seenBy;
                        seen.place = Qt.point(place.x, place.y);
                        seen.active = true;
                    }
                }
            }
            Loader {
                active: row.passing && footText.visible && !row.recalled
                x: row.outgoing ? footText.x - width - 6 : footText.x + footText.width + 6
                anchors.verticalCenter: footText.verticalCenter

                sourceComponent: Icon {
                    objectName: "passing"
                    name: "clock"
                    size: 14
                    color: Theme.dim
                    Accessible.role: Accessible.Graphic
                    Accessible.name: Words.of("chats.lifetime")
                }
            }
            Loader {
                active: row.revealable
                x: row.outgoing ? footText.x - width - 10 : footText.x + footText.width + 10

                sourceComponent: Text {
                    objectName: "reveal"
                    text: row.revealed ? Words.of("app.hide") : Words.of("message.lookAgain")
                    textFormat: Text.PlainText
                    color: Theme.accent
                    font { pixelSize: 12; weight: Font.DemiBold }

                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    TapHandler {
                        margin: 6
                        onTapped: list.revealChosen(row.localId, !row.revealed)
                    }
                }
            }
            Loader {
                active: row.removed
                x: row.outgoing ? footText.x - width - 10 : footText.x + footText.width + 10

                sourceComponent: Text {
                    objectName: "bringBack"
                    text: Words.of("message.bringBack")
                    color: Theme.accent
                    font { pixelSize: 12; weight: Font.DemiBold }

                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    TapHandler {
                        margin: 6
                        onTapped: list.bringBackChosen(row.localId)
                    }
                }
            }
            // Rare, so it is only created when needed.
            Loader {
                active: row.troubled
                anchors { right: parent.right; rightMargin: 20 }

                sourceComponent: Row {
                    readonly property bool failed: row.messageState === MessageList.Failed

                    spacing: 6

                    Icon {
                        anchors.verticalCenter: parent.verticalCenter
                        name: "warning"
                        size: 16
                        color: reason.color
                    }
                    Text {
                        id: reason
                        text: parent.failed ? Words.of("message.notSent") : Words.of("message.uncertain")
                        textFormat: Text.PlainText
                        color: parent.failed ? Theme.error : Theme.warning
                        font.pixelSize: 12
                    }
                    Text {
                        objectName: "repair"
                        visible: list.canSend
                        text: parent.failed ? Words.of("message.sendAgain") : Words.of("message.check")
                        textFormat: Text.PlainText
                        color: Theme.accent
                        font { pixelSize: 12; weight: Font.DemiBold }

                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        TapHandler {
                            margin: 6
                            onTapped: row.messageState === MessageList.Failed ? list.retryChosen(row.localId) : list.checkChosen(row.localId)
                        }
                    }
                }
            }
        }
    }

    PopupMenu {
        id: phoneMenu
        property string number
        function offer(phone, place) {
            number = phone;
            x = Math.max(8, Math.min(list.width - width - 8, place.x));
            y = place.y + 12 + height > list.height ? Math.max(8, place.y - height - 12) : place.y + 12;
            open();
        }
        parent: list
        actions: [
            { name: "copyPhone", icon: "copy", text: Words.of("phone.copy", { phone: number }), run: () => list.wordsCopied(number) },
            { name: "findPhone", icon: "search", text: Words.of("people.findPhone", { phone: number }), run: () => list.phoneChosen(number) }
        ]
    }
    // Created when asked for and gone when closed.
    Turn { id: turn; open: menu.active }
    Loader {
        id: menu
        property var message: ({ localId: undefined, row: undefined })
        property point place
        parent: list
        active: false
        sourceComponent: MessageMenu {
            id: popup
            message: menu.message
            ready: list.canSend
            // Beside the message, but inside the window.
            x: Math.max(8, Math.min(list.width - width - 8, menu.message.outgoing ? menu.place.x - width : menu.place.x))
            y: menu.place.y + 4 + height > list.height ? Math.max(8, menu.place.y - height - 4) : menu.place.y + 4
            visible: true
            onClosed: menu.active = false
            onReplyChosen: list.replyChosen(menu.message.localId)
            onReactionChosen: icon => list.reactionChosen(menu.message.localId, icon)
            onCopyChosen: list.copyChosen(menu.message.localId)
            onCopyPictureChosen: list.model.copyPicture(menu.message.localId)
            onTranslateChosen: list.translateChosen(menu.message.row)
            onPartCopyChosen: list.wordsCopied(menu.message.part)
            onPartForwardChosen: list.partForwardChosen(menu.message.part)
            onPartTranslateChosen: list.partTranslateChosen(menu.message.row, menu.message.part)
            onPinChosen: list.pinChosen(menu.message.localId)
            onForwardChosen: list.forwardChosen(menu.message.localId)
            onSaveChosen: list.saveChosen(menu.message.localId)
            onOpenChosen: list.openChosen(menu.message.localId)
            onFolderChosen: list.folderChosen(menu.message.localId)
            onKeepChosen: list.keepChosen(menu.message.localId)
            onRecallChosen: list.recallChosen(menu.message.localId)
            onHideChosen: list.hideChosen(menu.message.localId)
            onBringBackChosen: list.bringBackChosen(menu.message.localId)
            onSeveralChosen: {
                list.chosen = [];
                list.choosing = true;
                list.itemAtIndex(list.model.rowOf(menu.message.row))?.choose();
            }
        }
    }
    Loader {
        id: seen
        property var people: []
        property point place
        parent: list
        active: false
        sourceComponent: SeenList {
            messages: list.model
            people: seen.people
            x: Math.max(8, seen.place.x - width)
            y: seen.place.y - height - 6 < 8 ? seen.place.y + 22 : seen.place.y - height - 6
            visible: true
            onPersonChosen: id => {
                seen.active = false;
                list.senderChosen(id);
            }
            onClosed: seen.active = false
        }
    }
    onMovementStarted: {
        menu.active = false;
        seen.active = false;
    }

    AbstractButton {
        objectName: "toNewest"
        parent: list
        visible: list.toNewest > Math.min(200, list.height)
        z: 2
        anchors { right: parent.right; rightMargin: 24; bottom: parent.bottom; bottomMargin: 16 }
        width: 42
        height: 42
        text: Words.of("chat.toNewest")
        onClicked: list.jumpToNewest()
        background: Rectangle {
            radius: 21
            color: Theme.card
            border { width: 1; color: parent.visualFocus ? Theme.accent : Theme.line }
        }
        Icon {
            anchors.centerIn: parent
            name: "down"
        }
    }
}
