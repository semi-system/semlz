import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs

// Beside the messages: what was shared, who is in a group, how it is set, and the way out.
Rectangle {
    id: panel

    required property MessageModel messages
    required property ConversationModel conversations
    required property Groups groups
    required property Board board
    required property PinModel pins
    required property string title
    required property string face
    readonly property string key: messages.conversationKey
    readonly property bool isGroup: key.startsWith("g:")
    readonly property var group: groups.group
    readonly property bool owns: group.role === Groups.Owner
    readonly property bool pinned: conversations.revision >= 0 && conversations.isPinned(key)
    readonly property bool muted: conversations.revision >= 0 && conversations.isMuted(key)
    // "", "members", "settings", "board" or "shared".
    property string page
    property bool renaming
    // What the board shows: "all", "pins", "notes" or "polls".
    property string part: "all"
    function isPinned(what, item) {
        return pins.pins.some(pin => pin.what === what && pin.id === String(item));
    }
    function startRenaming() {
        page = "";
        scroll.contentY = 0;
        renaming = true;
    }
    function askToLeave() {
        leaving.active = true;
    }
    signal closeChosen()
    signal personChosen(string id)
    // Someone for the group, or a new group with this person.
    signal addChosen()
    signal clearChosen()
    signal textCopied(string text)
    signal picturesChosen(SharedModel shared, var localId)
    signal filmChosen(SharedModel shared, var localId, string url)
    signal linkChosen(string url)
    // Of one of the lists here, which is told as well.
    signal fileChosen(var shared, var localId)
    signal messageChosen(var localId)
    signal pollWanted()
    // A new note without an id.
    signal noteWanted(string note, string text)

    readonly property var settings: [
        { setting: Groups.JoinApproval, text: Words.of("group.setting.approval") },
        { setting: Groups.HistoryShared, text: Words.of("group.setting.history") },
        { setting: Groups.AdminsMarked, text: Words.of("group.setting.marked") },
        { setting: Groups.NamesLocked, text: Words.of("group.setting.names") },
        { setting: Groups.PinsLocked, text: Words.of("group.setting.pins") },
        { setting: Groups.NotesLocked, text: Words.of("group.setting.notes") },
        { setting: Groups.PollsLocked, text: Words.of("group.setting.polls") },
        { setting: Groups.WritingLocked, text: Words.of("group.setting.writing") }
    ]

    objectName: "detailsPanel"
    color: Theme.window
    onKeyChanged: {
        page = "";
        part = "all";
        renaming = false;
        scroll.contentY = 0;
    }
    Keys.onEscapePressed: page ? page = "" : closeChosen()

    component Heading: Text {
        leftPadding: 18
        height: 36
        verticalAlignment: Text.AlignVCenter
        color: Theme.dim
        font { pixelSize: 13; weight: Font.DemiBold }
    }
    // A line that leads somewhere.
    component Entry: AbstractButton {
        id: entry
        property string drawing
        property bool danger
        property bool leads: true
        width: parent?.width ?? 0
        height: visible ? 44 : 0
        background: Rectangle {
            anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
            radius: 10
            color: entry.hovered || entry.visualFocus ? Theme.hover : "transparent"
        }
        contentItem: Item {
            Icon {
                x: 18
                anchors.verticalCenter: parent.verticalCenter
                name: entry.drawing
                size: 20
                color: entry.danger ? Theme.error : Theme.dim
            }
            Text {
                anchors { left: parent.left; leftMargin: 50; right: parent.right; rightMargin: 40; verticalCenter: parent.verticalCenter }
                text: entry.text
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: entry.danger ? Theme.error : Theme.text
                font.pixelSize: 14
            }
            Icon {
                visible: entry.leads
                anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                name: "right"
                size: 16
            }
        }
        HoverHandler { cursorShape: Qt.PointingHandCursor }
    }
    component Quick: AbstractButton {
        id: quick
        property string drawing
        property bool on
        width: 66
        height: 72
        background: null
        contentItem: Column {
            spacing: 5
            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 38
                height: 38
                radius: 19
                color: quick.on ? Theme.selected : quick.hovered ? Theme.hover : Theme.field
                border { width: quick.visualFocus ? 2 : 0; color: Theme.accent }
                Icon {
                    anchors.centerIn: parent
                    name: quick.drawing
                    size: 19
                    color: quick.on ? Theme.accent : Theme.text
                }
            }
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: quick.text
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                lineHeight: 0.95
                color: Theme.dim
                font.pixelSize: 11
            }
        }
        HoverHandler { cursorShape: Qt.PointingHandCursor }
    }
    component Someone: Item {
        id: someone
        required property var modelData
        default property alias extra: extras.data
        property string note
        width: parent?.width ?? 0
        height: 52

        Rectangle {
            anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
            radius: 10
            color: hover.hovered ? Theme.hover : "transparent"
        }
        HoverHandler { id: hover }
        TapHandler { onTapped: panel.personChosen(someone.modelData.id) }
        Avatar {
            x: 18
            anchors.verticalCenter: parent.verticalCenter
            width: 34
            height: 34
            name: someone.modelData.name
            source: someone.modelData.avatar
        }
        Column {
            anchors { left: parent.left; leftMargin: 62; right: extras.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
            Text {
                width: parent.width
                text: someone.modelData.name || Theme.unnamed
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font.pixelSize: 14
            }
            Text {
                visible: text !== ""
                width: parent.width
                text: someone.note
                elide: Text.ElideRight
                color: Theme.dim
                font.pixelSize: 12
            }
        }
        Row {
            id: extras
            anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
        }
    }

    // One file or page.
    component SharedRow: Item {
        id: line
        required property var modelData
        property SharedModel shared
        width: parent?.width ?? ListView.view?.width ?? 0
        height: 56
        objectName: "shared " + modelData.localId

        Rectangle {
            anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
            radius: 10
            color: lineHover.hovered ? Theme.hover : "transparent"
        }
        HoverHandler { id: lineHover; cursorShape: Qt.PointingHandCursor }
        TapHandler {
            onTapped: {
                if (line.shared.what === SharedModel.Links)
                    panel.linkChosen(line.modelData.url);
                else
                    panel.fileChosen(line.shared, line.modelData.localId);
            }
        }
        Rectangle {
            x: 18
            anchors.verticalCenter: parent.verticalCenter
            width: 36
            height: 36
            radius: 8
            color: Theme.field
            Icon {
                anchors.centerIn: parent
                name: line.shared?.what === SharedModel.Links ? "link" : "file"
                size: 18
                color: Theme.accent
            }
        }
        Column {
            anchors { left: parent.left; leftMargin: 64; right: go.left; rightMargin: 6; verticalCenter: parent.verticalCenter }
            Text {
                width: parent.width
                text: line.modelData.name || line.modelData.url
                textFormat: Text.PlainText
                elide: line.shared?.what === SharedModel.Links ? Text.ElideRight : Text.ElideMiddle
                maximumLineCount: 1
                color: Theme.text
                font.pixelSize: 14
            }
            Text {
                width: parent.width
                text: [line.modelData.detail, line.modelData.time].filter(part => part).join(" · ")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.dim
                font.pixelSize: 12
            }
        }
        IconButton {
            id: go
            objectName: "goTo " + line.modelData.localId
            opacity: lineHover.hovered || hovered || visualFocus ? 1 : 0
            // What only the service knows is in no conversation here.
            visible: line.modelData.localId > 0
            anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
            drawing: "chat"
            drawingSize: 17
            text: Words.of("shared.goTo")
            onClicked: panel.messageChosen(line.modelData.localId)
        }
    }
    component SharedPicture: Item {
        id: tile
        required property var modelData
        property SharedModel shared
        objectName: "sharedPicture " + modelData.localId

        Rectangle {
            anchors.fill: parent
            anchors.margins: 2
            radius: 8
            color: Theme.field
        }
        Image {
            readonly property real sharp: Screen.devicePixelRatio
            anchors.fill: parent
            anchors.margins: 2
            source: tile.modelData.source ? tile.modelData.source + "?fill&radius=" + Math.round(8 * sharp) : ""
            sourceSize: Qt.size(Math.round(width * sharp), Math.round(height * sharp))
        }
        Rectangle {
            visible: tile.modelData.film
            anchors.centerIn: parent
            width: 30
            height: 30
            radius: 15
            color: "#99000000"
            Icon {
                anchors.centerIn: parent
                name: "play"
                size: 16
                color: "#ffffff"
            }
        }
        HoverHandler { cursorShape: Qt.PointingHandCursor }
        TapHandler {
            onTapped: {
                if (tile.modelData.film)
                    panel.filmChosen(tile.shared, tile.modelData.localId, tile.modelData.url);
                else
                    panel.picturesChosen(tile.shared, tile.modelData.localId);
            }
        }
        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: panel.messageChosen(tile.modelData.localId)
        }
    }

    SharedModel {
        id: pictures
        messages: panel.messages
        key: panel.key
        most: 6
    }
    SharedModel {
        id: files
        messages: panel.messages
        key: panel.key
        what: SharedModel.Files
        most: 3
    }
    SharedModel {
        id: links
        messages: panel.messages
        key: panel.key
        what: SharedModel.Links
        most: 3
    }

    Rectangle {
        width: 1
        height: parent.height
        color: Theme.line
        z: 1
    }
    Item {
        id: top
        width: parent.width
        height: 64
        IconButton {
            id: back
            objectName: "detailsBack"
            visible: panel.page !== ""
            x: 10
            anchors.verticalCenter: parent.verticalCenter
            drawing: "left"
            text: Words.of("details.back")
            onClicked: panel.page = ""
        }
        Text {
            x: back.visible ? 50 : 18
            height: parent.height
            verticalAlignment: Text.AlignVCenter
            text: panel.page === "members" ? Words.of("group.members", { count: panel.group.total ?? 0 })
                  : panel.page === "settings" ? Words.of("group.settings")
                  : panel.page === "board" ? Words.of("board.title")
                  : panel.page === "shared" ? Words.of("shared.title")
                  : Words.of(panel.isGroup ? "group.title" : "details.title")
            color: Theme.text
            font { pixelSize: 16; weight: Font.DemiBold }
        }
        IconButton {
            objectName: "closeDetails"
            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
            drawing: "close"
            text: Words.of("app.close")
            onClicked: panel.closeChosen()
        }
    }

    Flickable {
        id: scroll
        objectName: "details"
        visible: panel.page === ""
        anchors { left: parent.left; right: parent.right; top: top.bottom; bottom: parent.bottom }
        contentHeight: content.height
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: SmoothBar {}

        Column {
            id: content
            width: scroll.width
            bottomPadding: 18

            Item {
                width: parent.width
                height: 112
                Avatar {
                    id: face
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: 72
                    height: 72
                    name: panel.title
                    source: panel.face
                    HoverHandler { enabled: !panel.isGroup; cursorShape: Qt.PointingHandCursor }
                    TapHandler {
                        enabled: !panel.isGroup
                        onTapped: panel.personChosen(panel.key.slice(2))
                    }
                }
                IconButton {
                    objectName: "groupPicture"
                    visible: panel.group.mayRename ?? false
                    anchors { left: face.right; leftMargin: -22; bottom: face.bottom; bottomMargin: -4 }
                    enabled: !panel.groups.busy
                    drawing: "image"
                    drawingSize: 16
                    text: Words.of("group.changePicture")
                    background: Rectangle {
                        radius: width / 2
                        color: Theme.card
                        border { width: 1; color: Theme.line }
                    }
                    implicitWidth: 28
                    implicitHeight: 28
                    onClicked: {
                        chooser.active = true;
                        chooser.item.open();
                    }
                }
                Row {
                    visible: !panel.renaming
                    anchors { horizontalCenter: parent.horizontalCenter; top: face.bottom; topMargin: 6 }
                    Text {
                        objectName: "groupName"
                        width: Math.min(implicitWidth, panel.width - 90)
                        height: 34
                        verticalAlignment: Text.AlignVCenter
                        text: panel.title
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.text
                        font { pixelSize: 17; weight: Font.DemiBold }
                    }
                    IconButton {
                        objectName: "renameGroup"
                        visible: panel.group.mayRename ?? false
                        enabled: !panel.groups.busy
                        drawing: "pencil"
                        drawingSize: 16
                        text: Words.of("group.rename")
                        onClicked: panel.renaming = true
                    }
                }
                Loader {
                    active: panel.renaming
                    anchors { left: parent.left; right: parent.right; margins: 16; top: face.bottom; topMargin: 4 }
                    sourceComponent: TextInputField {
                        objectName: "groupNewName"
                        implicitHeight: 36
                        maximumLength: 100
                        text: panel.group.name
                        Accessible.name: Words.of("group.rename")
                        Component.onCompleted: {
                            forceActiveFocus();
                            selectAll();
                        }
                        onActiveFocusChanged: if (!activeFocus) panel.renaming = false
                        Keys.onEscapePressed: panel.renaming = false
                        onAccepted: {
                            if (text.trim() && text.trim() !== panel.group.name)
                                panel.groups.act(Groups.Rename, [], text.trim());
                            panel.renaming = false;
                        }
                    }
                }
            }
            Text {
                visible: text !== ""
                x: 18
                width: parent.width - 36
                horizontalAlignment: Text.AlignHCenter
                text: panel.group.about ?? ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 6
                elide: Text.ElideRight
                color: Theme.dim
                font.pixelSize: 13
            }
            Item { width: 1; height: 8 }
            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                Quick {
                    objectName: "quickMute"
                    drawing: panel.muted ? "bellOff" : "bell"
                    on: panel.muted
                    text: Words.of(panel.muted ? "chats.unmute" : "chats.mute")
                    onClicked: panel.conversations.mute(panel.key, panel.muted ? ConversationModel.NotAtAll : ConversationModel.Always)
                }
                Quick {
                    objectName: "quickPin"
                    drawing: "pin"
                    on: panel.pinned
                    text: Words.of(panel.pinned ? "chats.unpin" : "chats.pin")
                    onClicked: panel.conversations.setPinned(panel.key, !panel.pinned)
                }
                Quick {
                    objectName: "quickAdd"
                    enabled: !panel.groups.busy
                    drawing: "people"
                    text: Words.of(panel.isGroup ? "group.add" : "details.newGroup")
                    onClicked: panel.addChosen()
                }
                Quick {
                    objectName: "manageGroup"
                    visible: panel.group.manages ?? false
                    drawing: "sliders"
                    text: Words.of("group.manage")
                    onClicked: panel.page = "settings"
                }
                Quick {
                    objectName: "quickPerson"
                    visible: !panel.isGroup
                    drawing: "card"
                    text: Words.of("details.person")
                    onClicked: panel.personChosen(panel.key.slice(2))
                }
            }

            Heading {
                visible: panel.groups.waiting.length > 0
                text: Words.of("group.waiting", { count: panel.groups.waiting.length })
            }
            Repeater {
                model: panel.groups.waiting
                Someone {
                    id: guest
                    IconButton {
                        objectName: "letIn " + guest.modelData.id
                        enabled: !panel.groups.busy
                        drawing: "tick"
                        ink: Theme.accent
                        text: Words.of("group.letIn")
                        onClicked: panel.groups.act(Groups.LetIn, [guest.modelData.id])
                    }
                    IconButton {
                        objectName: "turnAway " + guest.modelData.id
                        enabled: !panel.groups.busy
                        drawing: "close"
                        text: Words.of("group.turnAway")
                        onClicked: panel.groups.act(Groups.TurnAway, [guest.modelData.id])
                    }
                }
            }

            Entry {
                objectName: "showMembers"
                visible: panel.group.id !== undefined
                drawing: "people"
                text: Words.of("group.members", { count: panel.group.total ?? 0 })
                onClicked: panel.page = "members"
            }
            Entry {
                objectName: "showBoard"
                visible: panel.isGroup
                drawing: "note"
                text: Words.of("board.title")
                onClicked: panel.page = "board"
            }
            Heading {
                visible: panel.isGroup && ((panel.group.link ?? "") !== "" || (panel.group.manages ?? false))
                text: Words.of("group.link")
            }
            Row {
                visible: (panel.group.link ?? "") !== ""
                x: 18
                spacing: 4
                Text {
                    objectName: "groupLink"
                    width: panel.width - 36 - 34 - (closeLink.visible ? 38 : 0)
                    height: 34
                    verticalAlignment: Text.AlignVCenter
                    text: panel.group.link ?? ""
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.accent
                    font.pixelSize: 13
                }
                IconButton {
                    objectName: "copyLink"
                    drawing: "copy"
                    text: Words.of("group.copyLink")
                    onClicked: panel.textCopied(panel.group.link)
                }
                IconButton {
                    id: closeLink
                    objectName: "closeLink"
                    visible: panel.group.manages ?? false
                    enabled: !panel.groups.busy
                    drawing: "trash"
                    text: Words.of("group.closeLink")
                    onClicked: panel.groups.act(Groups.CloseLink)
                }
            }
            ActionButton {
                objectName: "openLink"
                visible: panel.group.link === "" && panel.group.manages
                x: 10
                kind: "link"
                implicitHeight: 32
                enabled: !panel.groups.busy
                text: Words.of("group.openLink")
                onClicked: panel.groups.act(Groups.OpenLink)
            }

            Heading { text: Words.of("shared.pictures") }
            Grid {
                x: 14
                columns: 3
                Repeater {
                    model: pictures.items
                    SharedPicture {
                        shared: pictures
                        width: (panel.width - 28) / 3
                        height: width
                    }
                }
            }
            component Nothing: Text {
                x: 18
                height: visible ? 26 : 0
                text: Words.of("shared.none")
                color: Theme.dim
                font.pixelSize: 13
            }
            component All: ActionButton {
                x: 18
                width: parent.width - 36
                height: visible ? implicitHeight : 0
                implicitHeight: 34
                text: Words.of("shared.all")
            }
            Nothing { visible: pictures.items.length === 0 }
            All {
                objectName: "allPictures"
                visible: pictures.cut
                onClicked: panel.showAll(SharedModel.Pictures)
            }
            Heading { text: Words.of("shared.files") }
            Repeater {
                model: files.items
                SharedRow { shared: files }
            }
            Nothing { visible: files.items.length === 0 }
            All {
                objectName: "allFiles"
                visible: files.cut
                onClicked: panel.showAll(SharedModel.Files)
            }
            Heading { text: Words.of("shared.links") }
            Repeater {
                model: links.items
                SharedRow { shared: links }
            }
            Nothing { visible: links.items.length === 0 }
            All {
                objectName: "allLinks"
                visible: links.cut
                onClicked: panel.showAll(SharedModel.Links)
            }
            Item { width: 1; height: 10 }
            Entry {
                objectName: "clearHere"
                drawing: "trash"
                danger: true
                leads: false
                text: Words.of("chats.clear")
                onClicked: panel.clearChosen()
            }
            Entry {
                objectName: "leaveGroup"
                visible: panel.group.id !== undefined
                enabled: !panel.groups.busy
                drawing: "out"
                danger: true
                leads: false
                text: Words.of("group.leave")
                onClicked: leaving.active = true
            }
        }
    }

    Loader {
        anchors { left: parent.left; right: parent.right; top: top.bottom; bottom: parent.bottom }
        active: panel.page === "members"
        sourceComponent: ListView {
            objectName: "members"
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: SmoothBar {}
            model: panel.groups.members
            header: Item {
                width: ListView.view.width
                height: 46
                ActionButton {
                    objectName: "addMembers"
                    x: 18
                    width: parent.width - 36
                    implicitHeight: 36
                    enabled: !panel.groups.busy
                    text: Words.of("group.add")
                    onClicked: panel.addChosen()
                }
            }
            footer: Column {
                width: ListView.view.width

                Heading {
                    visible: panel.groups.blocked.length > 0
                    text: Words.of("group.blocked", { count: panel.groups.blocked.length })
                }
                Repeater {
                    model: panel.groups.blocked
                    Someone {
                        id: outsider
                        IconButton {
                            objectName: "unblock " + outsider.modelData.id
                            enabled: !panel.groups.busy
                            drawing: "undo"
                            text: Words.of("group.unblock")
                            onClicked: panel.groups.act(Groups.Unblock, [outsider.modelData.id])
                        }
                    }
                }
            }
            delegate: Someone {
                id: member
                width: ListView.view.width
                note: modelData.role === Groups.Owner ? Words.of("group.owner") : modelData.role === Groups.Deputy ? Words.of("group.deputy") : ""
                IconButton {
                    objectName: "member " + member.modelData.id
                    visible: member.modelData.removable
                    enabled: !panel.groups.busy
                    drawing: "more"
                    text: Words.of("group.manageMember")
                    onPressed: turn.press()
                    onClicked: {
                        // That of somebody else is opened at once.
                        if (!turn.opens() && menu.member.id === member.modelData.id)
                            return;
                        menu.member = member.modelData;
                        menu.parent = this;
                        menu.open();
                    }
                }
            }
        }
    }
    Loader {
        anchors { left: parent.left; right: parent.right; top: top.bottom; bottom: parent.bottom }
        active: panel.page === "settings"
        sourceComponent: ListView {
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: SmoothBar {}
            model: panel.settings
            delegate: Item {
                    id: choice
                    required property var modelData
                    width: ListView.view.width
                    height: Math.max(40, label.implicitHeight + 14)
                    Text {
                        id: label
                        anchors { left: parent.left; leftMargin: 18; right: toggle.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
                        text: choice.modelData.text
                        wrapMode: Text.Wrap
                        color: Theme.text
                        font.pixelSize: 14
                    }
                    ToggleSwitch {
                        id: toggle
                        objectName: "setting " + choice.modelData.setting
                        anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
                        enabled: !panel.groups.busy
                        checkable: false
                        // The server has the last word.
                        checked: panel.groups.settings[choice.modelData.setting] ?? false
                        Accessible.name: choice.modelData.text
                        onClicked: panel.groups.set(choice.modelData.setting, !checked)
                    }
                }
            footer: Column {
                width: ListView.view.width
                topPadding: 12
                Entry {
                    objectName: "dissolveGroup"
                    visible: panel.owns
                    drawing: "trash"
                    danger: true
                    leads: false
                    text: Words.of("group.dissolve")
                    enabled: !panel.groups.busy
                    onClicked: {
                        sure.about = { title: Words.of("group.dissolve.title", { name: panel.group.name }), message: Words.of("group.dissolve.message"), confirm: Words.of("group.dissolve"),
                                       run: () => panel.groups.act(Groups.Dissolve) };
                        sure.active = true;
                    }
                }
            }
        }
    }

    Loader {
        anchors { left: parent.left; right: parent.right; top: top.bottom; bottom: parent.bottom }
        active: panel.page === "board"
        sourceComponent: ListView {
            id: entries
            objectName: "board"
            clip: true
            spacing: 10
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: SmoothBar {}
            model: {
                const pins = panel.pins.pins.map((pin, place) => ({ pin: pin, place: place }));
                const items = panel.board.items;
                return panel.part === "pins" ? pins : panel.part === "notes" ? items.filter(item => !item.poll)
                       : panel.part === "polls" ? items.filter(item => item.poll) : pins.concat(items);
            }
            header: Column {
                x: 16
                spacing: 10
                bottomPadding: panel.part === "pins" ? 0 : 12
                Row {
                    spacing: 14
                    Repeater {
                        model: ["all", "pins", "notes", "polls"]
                        AbstractButton {
                            id: tab
                            required property string modelData
                            readonly property bool current: panel.part === modelData
                            objectName: "board " + modelData
                            height: 34
                            text: Words.of("board." + modelData)
                            onClicked: panel.part = modelData
                            contentItem: Text {
                                text: tab.text
                                verticalAlignment: Text.AlignVCenter
                                color: tab.current ? Theme.accent : tab.hovered || tab.visualFocus ? Theme.text : Theme.dim
                                font { pixelSize: 13; weight: tab.current ? Font.DemiBold : Font.Normal }
                            }
                            background: Rectangle {
                                visible: tab.current || tab.visualFocus
                                y: tab.height - 4
                                height: 2
                                radius: 1
                                color: Theme.accent
                            }
                        }
                    }
                }
                Row {
                    visible: panel.part !== "pins"
                    spacing: 8
                    ActionButton {
                        objectName: "boardPoll"
                        visible: panel.part !== "notes"
                        implicitHeight: 34
                        text: Words.of("poll.create")
                        onClicked: panel.pollWanted()
                    }
                    ActionButton {
                        objectName: "boardNote"
                        visible: panel.part !== "polls"
                        implicitHeight: 34
                        text: Words.of("note.create")
                        onClicked: panel.noteWanted("", "")
                    }
                }
            }
            delegate: Item {
                id: entry
                required property var modelData
                width: ListView.view.width
                height: inside.implicitHeight + 24
                Rectangle {
                    x: 16
                    width: parent.width - 32
                    height: parent.height
                    radius: 12
                    color: Theme.card
                    border { width: 1; color: Theme.line }
                }
                Loader {
                    id: inside
                    x: 28
                    y: 12
                    width: parent.width - 56
                    sourceComponent: entry.modelData.pin ? pinEntry : entry.modelData.poll ? pollEntry : noteEntry
                }
                Component {
                    id: pinEntry
                    Item {
                        objectName: "board pin " + entry.modelData.place
                        implicitHeight: Math.max(36, said.height)
                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        TapHandler { onTapped: panel.pins.open(entry.modelData.place) }
                        Icon {
                            y: 2
                            name: "pin"
                            size: 18
                            color: Theme.accent
                        }
                        Column {
                            id: said
                            anchors { left: parent.left; leftMargin: 28; right: first.visible ? first.left : release.left; rightMargin: 6 }
                            spacing: 4
                            Text {
                                width: parent.width
                                text: entry.modelData.pin.text
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                maximumLineCount: 3
                                elide: Text.ElideRight
                                color: Theme.text
                                font.pixelSize: 14
                            }
                            Text {
                                width: parent.width
                                text: {
                                    const who = panel.groups.members.find(member => member.id === entry.modelData.pin.creator)?.name;
                                    const by = who ? Words.of("pin.by", { name: who }) : Words.of("pin.pinned");
                                    return [entry.modelData.pin.name, by, entry.modelData.pin.time].filter(part => part).join(" · ");
                                }
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                color: Theme.dim
                                font.pixelSize: 12
                            }
                            Text {
                                visible: entry.modelData.pin.what === "message"
                                text: Words.of("pin.original")
                                color: Theme.accent
                                font { pixelSize: 13; weight: Font.DemiBold }
                            }
                        }
                        IconButton {
                            id: first
                            objectName: "boardFirst"
                            // Two people have no order of their own.
                            visible: panel.isGroup && entry.modelData.place > 0
                            anchors.right: release.left
                            enabled: !panel.pins.busy
                            drawing: "up"
                            drawingSize: 16
                            text: Words.of("pin.first")
                            onClicked: panel.pins.putFirst(entry.modelData.pin.id)
                        }
                        SureButton {
                            id: release
                            objectName: "boardRelease"
                            anchors.right: parent.right
                            enabled: !panel.pins.busy
                            drawing: "close"
                            text: Words.of("pin.release")
                            sureText: Words.of("pin.releaseSure")
                            onConfirmed: panel.pins.release(entry.modelData.pin.id)
                        }
                    }
                }
                Component {
                    id: pollEntry
                    PollCard {
                        board: panel.board
                        poll: entry.modelData.poll
                        onBoard: true
                        room: entry.width - 56 - (pinPoll.visible ? 30 : 0)

                        IconButton {
                            id: pinPoll
                            objectName: "pinPoll"
                            visible: !panel.isPinned("poll", entry.modelData.poll)
                            anchors { left: parent.right; top: parent.top; topMargin: -6 }
                            enabled: !panel.pins.busy
                            drawing: "pin"
                            drawingSize: 16
                            text: Words.of("message.pin")
                            onClicked: panel.pins.pinItem(true, entry.modelData.poll)
                        }
                    }
                }
                Component {
                    id: noteEntry
                    Column {
                        spacing: 6
                        Text {
                            width: parent.width
                            text: entry.modelData.text
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            color: Theme.text
                            font.pixelSize: 14
                        }
                        Item {
                            width: parent.width
                            height: 34
                            Text {
                                anchors { left: parent.left; right: tools.left; verticalCenter: parent.verticalCenter }
                                text: [entry.modelData.by, entry.modelData.time].filter(part => part).join(" · ")
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: Theme.dim
                                font.pixelSize: 12
                            }
                            Row {
                                id: tools
                                visible: entry.modelData.ours || (panel.group.manages ?? false)
                                anchors.right: parent.right
                                IconButton {
                                    objectName: "pinNote"
                                    visible: !panel.isPinned("note", entry.modelData.note)
                                    enabled: !panel.pins.busy
                                    drawing: "pin"
                                    drawingSize: 16
                                    text: Words.of("message.pin")
                                    onClicked: panel.pins.pinItem(false, entry.modelData.note)
                                }
                                IconButton {
                                    objectName: "editNote"
                                    drawing: "pencil"
                                    drawingSize: 16
                                    text: Words.of("note.edit")
                                    onClicked: panel.noteWanted(entry.modelData.note, entry.modelData.text)
                                }
                                SureButton {
                                    objectName: "removeNote"
                                    enabled: !panel.board.busy
                                    text: Words.of("note.remove")
                                    onConfirmed: panel.board.removeNote(entry.modelData.note)
                                }
                            }
                        }
                    }
                }
            }
            Text {
                anchors.centerIn: parent
                visible: entries.count === 0
                text: Words.of(panel.board.loading ? "app.loading" : "board.none")
                color: Theme.dim
                font.pixelSize: 14
            }
        }
    }

    property int sharedPart: SharedModel.Pictures
    function showAll(what) {
        sharedPart = what;
        page = "shared";
    }
    Loader {
        anchors { left: parent.left; right: parent.right; top: top.bottom; bottom: parent.bottom }
        active: panel.page === "shared"
        sourceComponent: Item {
            SharedModel {
                id: all
                messages: panel.messages
                key: panel.key
                what: panel.sharedPart
                most: 200
            }
            Segmented {
                id: parts
                x: 16
                options: [{ value: SharedModel.Pictures, text: Words.of("shared.pictures") }, { value: SharedModel.Files, text: Words.of("shared.files") },
                          { value: SharedModel.Links, text: Words.of("shared.links") }]
                value: panel.sharedPart
                onChosen: value => panel.sharedPart = value
            }
            GridView {
                objectName: "sharedGrid"
                visible: panel.sharedPart === SharedModel.Pictures
                anchors { left: parent.left; right: parent.right; top: parts.bottom; bottom: parent.bottom; leftMargin: 14; topMargin: 10 }
                model: visible ? all.items : []
                cellWidth: Math.floor((width - 14) / 3)
                cellHeight: cellWidth
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: SmoothBar {}
                onAtYEndChanged: if (atYEnd && all.cut && !all.loading) all.most += 200
                delegate: SharedPicture {
                    shared: all
                    width: GridView.view.cellWidth
                    height: width
                }
            }
            ListView {
                objectName: "sharedList"
                visible: panel.sharedPart !== SharedModel.Pictures
                anchors { left: parent.left; right: parent.right; top: parts.bottom; bottom: parent.bottom; topMargin: 10 }
                model: visible ? all.items : []
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: SmoothBar {}
                onAtYEndChanged: if (atYEnd && all.cut && !all.loading) all.most += 200
                delegate: SharedRow {
                    shared: all
                    width: ListView.view.width
                }
            }
            Text {
                anchors.centerIn: parent
                visible: all.items.length === 0 && !all.loading
                text: Words.of("shared.none")
                color: Theme.dim
                font.pixelSize: 14
            }
        }
    }

    Turn { id: turn; open: menu.visible }
    PopupMenu {
        id: menu
        property var member: ({})
        x: parent ? parent.width - width : 0
        y: 36
        margins: 8
        actions: [
            panel.owns && (member.role === Groups.Deputy
                ? { name: "demote", icon: "down", text: Words.of("group.demote"), run: () => panel.groups.act(Groups.Demote, [member.id]) }
                : { name: "promote", icon: "people", text: Words.of("group.promote"), run: () => panel.groups.act(Groups.Promote, [member.id]) }),
            panel.owns && { name: "handOver", icon: "forward", text: Words.of("group.handOver"), run: () => {
                const id = member.id;
                sure.about = { title: Words.of("group.handOver.title", { name: member.name }), message: Words.of("group.handOver.message"), confirm: Words.of("group.handOver"),
                               run: () => panel.groups.act(Groups.HandOver, [id]) };
                sure.active = true;
            } },
            { name: "remove", icon: "trash", danger: true, text: Words.of("group.remove"), run: () => {
                const id = member.id;
                sure.about = { title: Words.of("group.remove.title", { name: member.name }), message: "", confirm: Words.of("group.remove"),
                               run: () => panel.groups.act(Groups.Remove, [id]) };
                sure.active = true;
            } },
            { name: "block", icon: "lock", danger: true, text: Words.of("group.block"), run: () => {
                const id = member.id;
                sure.about = { title: Words.of("group.block.title", { name: member.name }), message: Words.of("group.block.message"), confirm: Words.of("group.block"),
                               run: () => panel.groups.act(Groups.Block, [id]) };
                sure.active = true;
            } }
        ].filter(action => action)
    }
    Loader {
        id: sure
        property var about: ({})
        active: false
        sourceComponent: Question {
            id: question
            title: sure.about.title
            message: sure.about.message
            visible: true
            onClosed: sure.active = false
            buttons: [
                ActionButton {
                    text: Words.of("app.cancel")
                    onClicked: question.close()
                },
                ActionButton {
                    objectName: "confirmGroup"
                    kind: "danger"
                    text: sure.about.confirm
                    onClicked: {
                        sure.about.run();
                        question.close();
                    }
                }
            ]
        }
    }
    Loader {
        id: leaving
        active: false
        sourceComponent: Question {
            id: leave
            title: Words.of("group.leave.title", { name: panel.group.name ?? "" })
            message: Words.of(panel.owns ? "group.leave.owner" : "group.leave.message")
            visible: true
            onClosed: leaving.active = false
            buttons: [
                ActionButton {
                    text: Words.of("app.cancel")
                    onClicked: leave.close()
                },
                ActionButton {
                    objectName: "confirmLeave"
                    kind: "danger"
                    text: Words.of("group.leave")
                    onClicked: {
                        panel.groups.act(silently.checked ? Groups.LeaveSilently : Groups.Leave);
                        leave.close();
                    }
                }
            ]
            TickBox {
                id: silently
                objectName: "silently"
                text: Words.of("group.leave.silently")
            }
        }
    }
    Loader {
        id: chooser
        active: false
        sourceComponent: FileDialog {
            title: Words.of("group.changePicture")
            nameFilters: [Words.of("files.pictures") + " (*.jpg *.jpeg *.png)"]
            onAccepted: {
                panel.groups.setPicture(selectedFile);
                chooser.active = false;
            }
            onRejected: chooser.active = false
        }
    }
}
