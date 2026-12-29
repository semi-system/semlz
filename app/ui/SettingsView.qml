import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs

// All choices, by subject. A new one is a row on a page here and a property of Preferences.
Item {
    id: settings

    required property AppLock appLock
    required property AccountController accounts
    required property MessageModel messages
    required property ConversationModel conversations
    required property HistoryFile historyFile
    required property HistoryFile phoneBackup
    required property HistoryFile moving
    required property CallController call
    // Of the account that is shown.
    property string face
    property string statusText
    property bool ended
    signal profileChosen()
    signal newAccountChosen()
    // Another account is shown from now on.
    signal accountPicked()
    signal signOutChosen()
    property string page: "account"
    readonly property var pages: [
        { name: "account", icon: "card", title: Words.of("settings.account"), body: account },
        { name: "accounts", icon: "people", title: Words.of("settings.accounts"), body: accountList },
        { name: "looks", icon: "palette", title: Words.of("settings.looks"), body: looks },
        { name: "calls", icon: "call", title: Words.of("settings.calls"), body: calls },
        { name: "privacy", icon: "lock", title: Words.of("lock.setting"), body: privacy },
        { name: "data", icon: "data", title: Words.of("settings.data"), body: data },
        { name: "about", icon: "info", title: Words.of("settings.about"), body: about },
        { name: "credits", icon: "note", title: Words.of("settings.credits"), body: credits }
    ]

    readonly property var here: pages.find(entry => entry.name === settings.page)

    Rectangle {
        id: list
        width: Math.min(230, parent.width * 0.3)
        height: parent.height
        color: Theme.sidebar

        Text {
            x: 20
            height: 64
            verticalAlignment: Text.AlignVCenter
            text: Words.of("settings.title")
            color: Theme.text
            font { pixelSize: 20; weight: Font.DemiBold }
        }
        Column {
            y: 64
            x: 8
            width: parent.width - 16
            spacing: 2

            Repeater {
                model: settings.pages

                AbstractButton {
                    id: entry
                    required property var modelData
                    readonly property bool here: settings.page === modelData.name

                    objectName: "page " + modelData.name
                    width: parent.width
                    height: 42
                    text: modelData.title
                    onClicked: settings.page = modelData.name
                    background: Rectangle {
                        radius: 10
                        color: entry.here ? Theme.selected : entry.hovered ? Theme.hover : "transparent"
                        border { width: entry.visualFocus ? 2 : 0; color: Theme.accent }
                    }
                    Icon {
                        x: 12
                        anchors.verticalCenter: parent.verticalCenter
                        name: entry.modelData.icon
                        size: 20
                        color: entry.here ? Theme.accent : Theme.dim
                    }
                    contentItem: Text {
                        leftPadding: 44
                        verticalAlignment: Text.AlignVCenter
                        text: entry.text
                        color: Theme.text
                        font { pixelSize: 15; weight: entry.here ? Font.DemiBold : Font.Normal }
                    }
                }
            }
        }
        AbstractButton {
            objectName: "versionBelow"
            anchors { left: parent.left; leftMargin: 20; bottom: parent.bottom; bottomMargin: 16 }
            text: Application.displayName + " " + Application.version
            onClicked: settings.page = "about"
            contentItem: Text {
                text: parent.text
                color: Theme.dim
                font { pixelSize: 13; underline: parent.hovered || parent.visualFocus }
            }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
        }
        Rectangle {
            anchors.right: parent.right
            width: 1
            height: parent.height
            color: Theme.line
        }
    }
    Flickable {
        objectName: "settingsScroll"
        anchors { left: list.right; right: parent.right; top: parent.top; bottom: parent.bottom }
        contentHeight: page.height + 60
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: SmoothBar {}

        Column {
            id: page
            x: 36
            y: 0
            width: Math.min(parent.width - 72, 640)
            spacing: 10

            Text {
                height: 64
                verticalAlignment: Text.AlignVCenter
                text: settings.here.title
                color: Theme.text
                font { pixelSize: 20; weight: Font.DemiBold }
            }
            Loader {
                width: parent.width
                sourceComponent: settings.here.body
            }
        }
    }

    // One that the service keeps, for all devices. A switch, or a menu if there are several `values`.
    component AccountSetting: SettingRow {
        id: kept
        required property string name
        property var values: []
        property bool explained
        readonly property bool online: settings.accounts.status === AccountController.Online
        readonly property var value: settings.accounts.settings[name]
        readonly property bool known: value !== undefined

        enabled: known && online
        opacity: enabled ? 1 : 0.5
        title: Words.of("setting." + name)
        detail: known ? (explained ? Words.of("setting." + name + ".detail") : "")
                      : Words.of(online ? "settings.seen.asking" : "settings.seen.offline")

        Loader {
            sourceComponent: kept.values.length > 0 ? several : single
        }
        Component {
            id: single

            ToggleSwitch {
                objectName: "setting " + kept.name
                text: kept.title
                checked: kept.value === 1
                onToggled: {
                    settings.accounts.changeSetting(kept.name, checked ? 1 : 0);
                    // What it shows is what the service says.
                    checked = Qt.binding(() => kept.value === 1);
                }
            }
        }
        Component {
            id: several

            ActionButton {
                id: choose
                objectName: "setting " + kept.name
                implicitHeight: 34
                text: kept.known ? Words.of("setting." + kept.name + "." + kept.value) : ""
                onPressed: turn.press()
                onClicked: if (turn.opens()) menu.open()

                Turn { id: turn; open: menu.visible }
                PopupMenu {
                    id: menu
                    x: choose.width - width
                    y: choose.height + 6
                    actions: kept.values.map(value => ({
                        name: kept.name + " " + value, icon: "people", ticked: kept.value === value,
                        text: Words.of("setting." + kept.name + "." + value),
                        run: () => settings.accounts.changeSetting(kept.name, value)
                    }))
                }
            }
        }
    }
    component DeviceSetting: SettingRow {
        id: chooser
        // As it is called in `Preferences` and among the devices.
        required property string sort
        required property string icon
        readonly property string chosen: Preferences[sort]
        // Undefined until somebody has looked.
        readonly property var plugged: settings.call.devices[sort]
        readonly property var current: plugged?.find(device => device.id === chosen)

        title: Words.of("settings." + sort)
        detail: !plugged ? "" : plugged.length === 0 ? Words.of("settings.device.none")
              : chosen && !current ? Words.of("settings.device.away") : ""

        ActionButton {
            id: choose
            objectName: "choose " + chooser.sort
            width: Math.min(implicitWidth, 300)
            implicitHeight: 34
            text: chooser.current?.name ?? Words.of("settings.device.system")
            onPressed: turn.press()
            onClicked: {
                if (!turn.opens())
                    return;
                settings.call.findDevices();
                menu.open();
            }

            Turn { id: turn; open: menu.visible }

            PopupMenu {
                id: menu
                x: choose.width - width
                y: choose.height + 6
                actions: [{ id: "", name: Words.of("settings.device.system") }].concat(chooser.plugged ?? []).map((device, place) => ({
                    name: chooser.sort + " " + place, icon: chooser.icon, text: device.name,
                    ticked: device.id === (chooser.current?.id ?? ""),
                    run: () => Preferences[chooser.sort] = device.id
                }))
            }
        }
    }
    component FolderSetting: SettingRow {
        id: place
        // As it is called in `Preferences`.
        required property string choice

        title: Words.of("settings." + choice)
        // Again whenever it changes.
        detail: Preferences[choice] !== undefined ? Preferences.place(choice) : ""
        Row {
            spacing: 8
            ActionButton {
                objectName: "usual " + place.choice
                visible: Preferences[place.choice] !== ""
                implicitHeight: 34
                text: Words.of("settings.folder.usual")
                onClicked: Preferences[place.choice] = ""
            }
            ActionButton {
                objectName: "choose " + place.choice
                implicitHeight: 34
                text: Words.of("settings.folder.choose")
                onClicked: folders.active = true

                Loader {
                    id: folders
                    active: false
                    sourceComponent: FolderDialog {
                        title: place.title
                        onAccepted: {
                            Preferences.setFolder(place.choice, selectedFolder);
                            folders.active = false;
                        }
                        onRejected: folders.active = false
                    }
                    onLoaded: item.open()
                }
            }
        }
    }
    component Heading: Text {
        topPadding: 10
        color: Theme.dim
        font { pixelSize: 13; weight: Font.DemiBold }
    }

    Component {
        id: accountList

        Column {
            spacing: 8

            Repeater {
                model: settings.accounts.all

                AbstractButton {
                    id: person
                    required property var modelData
                    readonly property bool current: modelData.account === settings.accounts.current

                    objectName: current ? "current" : "other"
                    width: parent.width
                    height: 60
                    text: modelData.name || Theme.unnamed
                    Accessible.role: Accessible.RadioButton
                    Accessible.checked: current
                    onClicked: {
                        settings.accounts.current = modelData.account;
                        settings.accountPicked();
                    }
                    background: Rectangle {
                        radius: 11
                        color: person.hovered ? Theme.hover : Theme.sidebar
                        border { width: person.visualFocus || person.current ? 2 : 1; color: person.visualFocus || person.current ? Theme.accent : Theme.line }
                    }
                    Avatar {
                        x: 14
                        anchors.verticalCenter: parent.verticalCenter
                        width: 38
                        height: 38
                        name: person.text
                        source: person.modelData.avatar
                    }
                    contentItem: Text {
                        leftPadding: 60
                        rightPadding: 56
                        verticalAlignment: Text.AlignVCenter
                        text: person.text
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.text
                        font { pixelSize: 15; weight: person.current ? Font.DemiBold : Font.Normal }
                    }
                    Icon {
                        anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
                        visible: person.current
                        name: "tick"
                        size: 20
                        color: Theme.accent
                    }
                    Badge {
                        objectName: "unreadThere"
                        anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
                        count: person.current ? 0 : person.modelData.unread
                    }
                }
            }
            ActionButton {
                objectName: "addAccount"
                implicitHeight: 34
                text: Words.of("account.add")
                onClicked: settings.newAccountChosen()
            }
        }
    }
    Component {
        id: account

        Column {
            spacing: 10
            readonly property bool online: settings.accounts.status === AccountController.Online
            // The service refuses while there is no connection.
            function ask() {
                if (online)
                    settings.accounts.loadSettings();
            }
            Component.onCompleted: ask()
            onOnlineChanged: ask()

            Rectangle {
                width: parent.width
                height: about.height + 36
                radius: 11
                color: Theme.sidebar
                border { width: 1; color: Theme.line }

                Avatar {
                    x: 18
                    y: 18
                    width: 56
                    height: 56
                    name: settings.accounts.name
                    source: settings.face
                }
                Column {
                    id: about
                    anchors { left: parent.left; leftMargin: 90; right: parent.right; rightMargin: 18; top: parent.top; topMargin: 18 }
                    spacing: 3

                    Text {
                        objectName: "accountName"
                        width: parent.width
                        text: settings.accounts.name || Theme.unnamed
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Theme.text
                        font { pixelSize: 17; weight: Font.DemiBold }
                    }
                    Text {
                        text: settings.statusText
                        color: Theme.dim
                        bottomPadding: 9
                        font.pixelSize: 13
                    }
                    Flow {
                        width: parent.width
                        spacing: 8

                        ActionButton {
                            objectName: "editOwn"
                            visible: !settings.ended
                            implicitHeight: 34
                            text: Words.of("own.title")
                            onClicked: settings.profileChosen()
                        }
                        ActionButton {
                            objectName: "addAccount"
                            implicitHeight: 34
                            text: Words.of("account.add")
                            onClicked: settings.newAccountChosen()
                        }
                        ActionButton {
                            objectName: "signOut"
                            implicitHeight: 34
                            text: settings.ended ? Words.of("account.deleteData") : Words.of("account.signOut")
                            onClicked: settings.signOutChosen()
                        }
                    }
                }
            }
            Text {
                width: parent.width
                text: Words.of("settings.account.only")
                wrapMode: Text.Wrap
                color: Theme.dim
                font.pixelSize: 13
            }
            Heading { text: Words.of("settings.news") }
            SettingRow {
                title: Words.of("settings.notify")
                ToggleSwitch {
                    objectName: "notify"
                    text: Words.of("settings.notify")
                    checked: Preferences.notify
                    onToggled: Preferences.notify = checked
                }
            }
            SettingRow {
                enabled: Preferences.notify
                opacity: enabled ? 1 : 0.5
                title: Words.of("settings.notifyContent")
                detail: Words.of("settings.notifyContent.detail")
                ToggleSwitch {
                    objectName: "notifyContent"
                    text: Words.of("settings.notifyContent")
                    checked: Preferences.notifyContent
                    onToggled: Preferences.notifyContent = checked
                }
            }
            SettingRow {
                title: Words.of("settings.takeCalls")
                detail: Words.of("settings.takeCalls.detail")
                ToggleSwitch {
                    objectName: "takeCalls"
                    text: Words.of("settings.takeCalls")
                    checked: Preferences.takeCalls
                    onToggled: Preferences.takeCalls = checked
                }
            }
            Heading { text: Words.of("settings.messages") }
            SettingRow {
                title: Words.of("settings.previewLinks")
                detail: Words.of("settings.previewLinks.detail")
                ToggleSwitch {
                    objectName: "previewLinks"
                    text: Words.of("settings.previewLinks")
                    checked: Preferences.previewLinks
                    onToggled: Preferences.previewLinks = checked
                }
            }
            SettingRow {
                title: Words.of("settings.suggestStickers")
                detail: Words.of("settings.suggestStickers.detail")
                ToggleSwitch {
                    objectName: "suggestStickers"
                    text: Words.of("settings.suggestStickers")
                    checked: Preferences.suggestStickers
                    onToggled: Preferences.suggestStickers = checked
                }
            }
            SettingRow {
                title: Words.of("settings.fetchAhead")
                detail: Words.of("settings.fetchAhead.detail")
                ToggleSwitch {
                    objectName: "fetchAhead"
                    text: Words.of("settings.fetchAhead")
                    checked: Preferences.fetchAhead
                    onToggled: Preferences.fetchAhead = checked
                }
            }
            SettingRow {
                title: Words.of("settings.recalled")
                detail: ({
                    ask: Words.of("settings.recalled.askDetail"),
                    show: Words.of("settings.recalled.showDetail"),
                    hide: Words.of("settings.recalled.hideDetail")
                })[Preferences.recalled] + " " + Words.of("settings.recalled.note")
                Segmented {
                    options: [{ value: "ask", text: Words.of("settings.recalled.ask") }, { value: "show", text: Words.of("settings.recalled.show") }, { value: "hide", text: Words.of("settings.recalled.hide") }]
                    value: Preferences.recalled
                    onChosen: value => Preferences.recalled = value
                }
            }
            SettingRow {
                title: Words.of("settings.showRemoved")
                detail: Words.of("settings.showRemoved.detail")
                ToggleSwitch {
                    objectName: "showRemoved"
                    text: Words.of("settings.showRemoved")
                    checked: Preferences.showRemoved
                    onToggled: Preferences.showRemoved = checked
                }
            }
            SettingRow {
                enabled: settings.accounts.status === AccountController.Online
                opacity: enabled ? 1 : 0.5
                title: Words.of("settings.twoBoxes")
                detail: Words.of("settings.twoBoxes.detail")
                ToggleSwitch {
                    objectName: "twoBoxes"
                    text: Words.of("settings.twoBoxes")
                    checked: settings.conversations.twoBoxes
                    onToggled: {
                        settings.conversations.setTwoBoxes(checked);
                        // What it shows is what the service says.
                        checked = Qt.binding(() => settings.conversations.twoBoxes);
                    }
                }
            }
            Heading { text: Words.of("settings.privacy") }
            SettingRow {
                title: Words.of("settings.tellSeen")
                detail: Words.of("settings.tellSeen.detail")
                ToggleSwitch {
                    objectName: "tellSeen"
                    text: Words.of("settings.tellSeen")
                    checked: !Preferences.tellSeen
                    onToggled: Preferences.tellSeen = !checked
                }
            }
            SettingRow {
                title: Words.of("settings.tellTyping")
                detail: Words.of("settings.tellTyping.detail")
                ToggleSwitch {
                    objectName: "tellTyping"
                    text: Words.of("settings.tellTyping")
                    checked: !Preferences.tellTyping
                    onToggled: Preferences.tellTyping = !checked
                }
            }
            SettingRow {
                title: Words.of("settings.showPresence")
                detail: Words.of("settings.showPresence.detail")
                ToggleSwitch {
                    objectName: "showPresence"
                    text: Words.of("settings.showPresence")
                    checked: Preferences.showPresence
                    onToggled: Preferences.showPresence = checked
                }
            }
            Heading { text: Words.of("settings.data") }
            FolderSetting { choice: "downloads" }
            FolderSetting { choice: "recordings" }
            Heading { text: Words.of("settings.ofAccount") }
            AccountSetting { name: "display_seen_status"; explained: true }
            AccountSetting { name: "show_online_status"; explained: true }
            AccountSetting { name: "view_birthday"; explained: true; values: [0, 1, 2] }
            AccountSetting { name: "receive_message"; values: [1, 2] }
            AccountSetting { name: "accept_stranger_call"; values: [3, 4, 2] }
            Heading { text: Words.of("settings.strangers") }
            AccountSetting { name: "add_friend_via_phone" }
            AccountSetting { name: "add_friend_via_qr" }
            AccountSetting { name: "add_friend_via_group" }
            AccountSetting { name: "add_friend_via_contact" }
            AccountSetting { name: "display_on_recommend_friend" }
        }
    }
    Component {
        id: looks

        Column {
            spacing: 10
            // Someone may be working on a file. Once this page is there, because all texts change with it.
            Component.onCompleted: Qt.callLater(() => Language.reload())

            SettingRow {
                title: Words.of("settings.language")
                LanguageButton {}
            }
            SettingRow {
                title: Words.of("settings.language.own")
                detail: Language.unusable.length > 0 ? Words.of("settings.language.unreadable", { files: Language.unusable.join(", ") })
                                                     : Words.of("settings.language.ownDetail")
                ActionButton {
                    objectName: "openLanguages"
                    text: Words.of("settings.language.openFolder")
                    onClicked: Language.openFolder()
                }
            }
            SettingRow {
                title: Words.of("settings.colors")
                Segmented {
                    options: [{ value: "system", text: Words.of("settings.colors.system") }, { value: "light", text: Words.of("settings.colors.light") }, { value: "dark", text: Words.of("settings.colors.dark") }]
                    value: Preferences.theme
                    onChosen: value => Preferences.theme = value
                }
            }
            SettingRow {
                title: Words.of("settings.textSize")
                Segmented {
                    options: [{ value: 13, text: Words.of("settings.textSize.small") }, { value: 15, text: Words.of("settings.textSize.medium") }, { value: 17, text: Words.of("settings.textSize.large") }, { value: 20, text: Words.of("settings.textSize.huge") }]
                    value: Preferences.textSize
                    onChosen: value => Preferences.textSize = value
                }
            }
            SettingRow {
                title: Words.of("settings.sendWith")
                detail: Preferences.enterSends ? Words.of("settings.sendWith.shiftEnter") : Words.of("settings.sendWith.enter")
                Segmented {
                    options: [{ value: true, text: "Enter" }, { value: false, text: "Ctrl + Enter" }]
                    value: Preferences.enterSends
                    onChosen: value => Preferences.enterSends = value
                }
            }
            SettingRow {
                title: Words.of("settings.list")
                Segmented {
                    options: [{ value: false, text: Words.of("settings.list.roomy") }, { value: true, text: Words.of("settings.list.compact") }]
                    value: Preferences.compactList
                    onChosen: value => Preferences.compactList = value
                }
            }
            Heading { text: Words.of("settings.smoothness") }
            SettingRow {
                title: Words.of("settings.frameRate")
                detail: Preferences.frameRate < 0 ? Words.of("settings.frameRate.noLimitDetail")
                    : Words.of(Preferences.frameRate > 0 ? "settings.frameRate.ownDetail" : "settings.frameRate.detail", { rate: Math.round(Screen.refreshRate || 60) })
                Row {
                    spacing: 8
                    TextInputField {
                        objectName: "ownFrameRate"
                        visible: Preferences.frameRate > 0
                        width: 64
                        implicitHeight: 36
                        horizontalAlignment: TextInput.AlignHCenter
                        inputMethodHints: Qt.ImhDigitsOnly
                        validator: IntValidator { bottom: 10; top: 999 }
                        text: Preferences.frameRate
                        wrong: !acceptableInput
                        Accessible.name: Words.of("settings.frameRate")
                        onTextEdited: if (acceptableInput) Preferences.frameRate = Number(text)
                    }
                    Segmented {
                        id: pace
                        options: [{ value: 0, text: Words.of("settings.frameRate.display") }, { value: 60, text: Words.of("settings.frameRate.own") }, { value: -1, text: Words.of("settings.noLimit") }]
                        value: Preferences.frameRate > 0 ? 60 : Preferences.frameRate
                        onChosen: value => { if (value !== pace.value) Preferences.frameRate = value }
                    }
                }
            }
            Heading { text: Words.of("settings.starting") }
            SettingRow {
                title: Words.of("settings.withSystem")
                detail: Words.of("settings.withSystem.detail")
                ToggleSwitch {
                    objectName: "startWithSystem"
                    text: Words.of("settings.withSystem")
                    checked: Preferences.startWithSystem
                    onToggled: Preferences.startWithSystem = checked
                }
            }
            SettingRow {
                title: Words.of("settings.closing")
                detail: Preferences.stayInTray ? Words.of("settings.closing.staysDetail") : Words.of("settings.closing.quitsDetail")
                Segmented {
                    options: [{ value: true, text: Words.of("settings.closing.stays") }, { value: false, text: Words.of("settings.closing.quits") }]
                    value: Preferences.stayInTray
                    onChosen: value => Preferences.stayInTray = value
                }
            }
        }
    }
    Component {
        id: calls

        Column {
            spacing: 10
            Component.onCompleted: settings.call.findDevices()

            DeviceSetting { sort: "microphone"; icon: "microphone" }
            DeviceSetting { sort: "loudspeaker"; icon: "loudspeaker" }
            DeviceSetting { sort: "camera"; icon: "camera" }

            SettingRow {
                title: Words.of("settings.openH264")
                // Cisco wants its sentence to stand here, word for word.
                detail: Words.of("settings.openH264.detail") + "\nOpenH264 Video Codec provided by Cisco Systems, Inc."
                Row {
                    spacing: 12
                    ActionButton {
                        objectName: "codecTerms"
                        implicitHeight: 34
                        text: Words.of("settings.openH264.terms")
                        onClicked: terms.active = true
                    }
                    ToggleSwitch {
                        objectName: "openH264"
                        anchors.verticalCenter: parent.verticalCenter
                        text: Words.of("settings.openH264")
                        checked: Preferences.openH264
                        onToggled: Preferences.openH264 = checked
                    }
                }
            }
            Loader {
                id: terms
                visible: false
                active: false
                sourceComponent: LicenceText {
                    title: Words.of("settings.openH264")
                    text: settings.call.codecTerms()
                    visible: true
                    onClosed: terms.active = false
                }
            }
        }
    }
    Component {
        id: privacy

        Column {
            spacing: 10

            SettingRow {
                title: Words.of("lock.setting")
                detail: Words.of(settings.appLock.enabled ? "lock.setting.on" : "lock.setting.off")
                Row {
                    spacing: 8
                    ActionButton {
                        objectName: "removePasscode"
                        visible: settings.appLock.enabled
                        text: Words.of("lock.remove")
                        onClicked: passcode.ask(true)
                    }
                    ActionButton {
                        objectName: "setPasscode"
                        text: Words.of(settings.appLock.enabled ? "lock.change" : "lock.set")
                        onClicked: passcode.ask(false)
                    }
                }
            }
            Loader {
                id: passcode
                property bool removing
                function ask(removes) {
                    removing = removes;
                    active = true;
                }
                visible: false
                active: false
                sourceComponent: PasscodeDialog {
                    appLock: settings.appLock
                    removing: passcode.removing
                    visible: true
                    onClosed: passcode.active = false
                }
            }
            SettingRow {
                visible: settings.appLock.enabled
                title: Words.of("lock.after")
                Segmented {
                    options: [1, 5, 15, 60].map(minutes => ({ value: minutes, text: Words.of("lock.minutes", { count: minutes }) }))
                             .concat([{ value: 0, text: Words.of("lock.never") }])
                    value: Preferences.lockAfter
                    onChosen: value => Preferences.lockAfter = value
                }
            }
        }
    }
    Component {
        id: data

        Column {
            spacing: 10
            Component.onCompleted: settings.messages.measurePictures()

            HistoryCard {
                messages: settings.messages
                ready: settings.accounts.status === AccountController.Online
            }
            MovingCard {
                keeper: settings.moving
                ready: settings.accounts.status === AccountController.Online
                canOffer: ready || settings.accounts.status === AccountController.Offline
            }
            HistoryFileCard {
                objectName: "historyFileCard"
                keeper: settings.historyFile
                ready: settings.accounts.status === AccountController.Online
            }
            PhoneBackupCard {
                keeper: settings.phoneBackup
                ready: settings.accounts.status === AccountController.Online
            }
            SettingRow {
                title: Words.of("settings.pictures")
                detail: settings.messages.pictureSpace ? Words.of("settings.pictures.detail", { size: settings.messages.pictureSpace }) : Words.of("settings.pictures.measuring")
                ActionButton {
                    objectName: "clearPictures"
                    implicitHeight: 34
                    text: Words.of("app.delete")
                    onClicked: settings.messages.clearPictures()
                }
            }
            SettingRow {
                title: Words.of("settings.pictures.room")
                detail: Words.of("settings.pictures.room.detail")
                Segmented {
                    objectName: "pictureRoom"
                    options: [500, 1024, 2048, 5120, 10240, 0].map(room => ({
                        value: room,
                        text: room === 0 ? Words.of("settings.noLimit") : room < 1024 ? Words.of("settings.log.megabytes", { size: room }) : Words.of("settings.gigabytes", { size: room / 1024 })
                    }))
                    value: Preferences.pictureRoom
                    onChosen: value => Preferences.pictureRoom = value
                }
            }
            SettingRow {
                title: Words.of("settings.encrypted")
                detail: settings.accounts.keysInFile ? Words.of("settings.encrypted.file")
                                                     : Words.of("settings.encrypted.store")
            }
            Heading { text: Words.of("settings.log") }
            SettingRow {
                title: Words.of("settings.log.days")
                detail: Words.of("settings.log.detail")
                Segmented {
                    objectName: "logDays"
                    options: [1, 7, 14, 30].map(days => ({ value: days, text: Words.of("settings.log.forDays", { count: days }) }))
                    value: Preferences.logDays
                    onChosen: value => Preferences.logDays = value
                }
            }
            SettingRow {
                title: Words.of("settings.log.size")
                detail: Words.of("settings.log.size.detail")
                Segmented {
                    objectName: "logSize"
                    options: [1, 2, 10, 50].map(size => ({ value: size, text: Words.of("settings.log.megabytes", { size: size }) }))
                    value: Preferences.logSize
                    onChosen: value => Preferences.logSize = value
                }
            }
        }
    }
    Component {
        id: credits

        Column {
            spacing: 10

            Text {
                width: parent.width
                text: Words.of("settings.credits.detail", { app: Application.displayName })
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                lineHeight: 1.2
                color: Theme.dim
                font.pixelSize: 14
            }
            // Several hundred, of which only those that are seen exist.
            ListView {
                id: libraries
                objectName: "credits"
                width: parent.width
                height: settings.height - 180
                clip: true
                spacing: 2
                reuseItems: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: SmoothBar {}
                model: Credits { id: made }

                delegate: AbstractButton {
                    id: library
                    required property int index
                    required property string name
                    required property string version
                    required property string licence

                    objectName: "credit " + name
                    width: ListView.view.width - 14
                    height: 52
                    text: name
                    onClicked: {
                        full.row = index;
                        full.name = name + " " + version;
                        full.active = true;
                    }
                    background: Rectangle {
                        radius: 9
                        color: library.hovered || library.visualFocus ? Theme.hover : "transparent"
                    }
                    contentItem: Item {
                        Text {
                            anchors { left: parent.left; leftMargin: 12; right: parent.right; rightMargin: 12; top: parent.top; topMargin: 7 }
                            text: library.name + "  " + library.version
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: Theme.text
                            font.pixelSize: 14
                        }
                        Text {
                            anchors { left: parent.left; leftMargin: 12; right: parent.right; rightMargin: 12; bottom: parent.bottom; bottomMargin: 7 }
                            text: library.licence
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: Theme.dim
                            font.pixelSize: 12
                        }
                    }
                }
            }
            Loader {
                id: full
                property int row
                property string name
                visible: false
                active: false
                sourceComponent: LicenceText {
                    title: full.name
                    text: made.text(full.row)
                    visible: true
                    onClosed: full.active = false
                }
            }
        }
    }
    Component {
        id: about

        Column {
            spacing: 10

            Row {
                bottomPadding: 6
                spacing: 18
                Image {
                    width: 72
                    height: 72
                    source: "qrc:/icon/icon.png"
                    sourceSize: Qt.size(Math.round(72 * Screen.devicePixelRatio), Math.round(72 * Screen.devicePixelRatio))
                }
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 4
                    Text {
                        text: Application.displayName
                        color: Theme.text
                        font { pixelSize: 22; weight: Font.DemiBold }
                    }
                    Text {
                        objectName: "version"
                        text: Words.of("settings.version", { version: Application.version })
                        color: Theme.dim
                        font.pixelSize: 15
                    }
                }
            }
            SettingRow {
                title: Words.of("update.title")
                detail: Updater.state === Updater.Looking ? Words.of("update.looking")
                        : Updater.state === Updater.Current ? Words.of("update.current")
                        : Updater.state === Updater.Failed ? Words.of("update.failed")
                        : Updater.state === Updater.Fetching ? Words.of("update.fetching", { percent: Math.round(Updater.progress * 100) })
                        : Updater.state === Updater.Ready ? Words.of("update.installing")
                        : Updater.version !== "" ? Words.of("update.available", { app: Application.displayName, version: Updater.version }) : ""
                ActionButton {
                    objectName: "getUpdateHere"
                    visible: Updater.state === Updater.Available || Updater.state === Updater.Failed && Updater.version !== ""
                    kind: "main"
                    text: Words.of(Updater.state === Updater.Failed ? "app.retry" : Updater.installs ? "update.install" : "update.open")
                    onClicked: Updater.get()
                }
                ActionButton {
                    objectName: "lookForUpdate"
                    visible: Updater.version === ""
                    enabled: Updater.state !== Updater.Looking
                    text: Words.of("update.look")
                    onClicked: Updater.look()
                }
            }
            SettingRow {
                title: Words.of("update.daily")
                detail: Words.of("update.dailyDetail")
                ToggleSwitch {
                    objectName: "lookForUpdates"
                    checked: Preferences.lookForUpdates
                    Accessible.name: parent.title ?? Words.of("update.daily")
                    onToggled: Preferences.lookForUpdates = checked
                }
            }
            SettingRow {
                title: Words.of("settings.website")
                detail: Support.website
                ActionButton {
                    objectName: "openWebsite"
                    implicitHeight: 34
                    text: Words.of("settings.website.open")
                    onClicked: Support.openWebsite()
                }
            }
            SettingRow {
                title: Words.of("settings.report")
                detail: Words.of("settings.report.detail")
                Row {
                    spacing: 8
                    ActionButton {
                        objectName: "saveLog"
                        implicitHeight: 34
                        text: Words.of("settings.report.log")
                        onClicked: logPlace.active = true

                        Loader {
                            id: logPlace
                            active: false
                            sourceComponent: FileDialog {
                                title: Words.of("settings.report.log")
                                fileMode: FileDialog.SaveFile
                                defaultSuffix: "txt"
                                nameFilters: ["TXT (*.txt)"]
                                onAccepted: {
                                    Support.saveLog(selectedFile);
                                    logPlace.active = false;
                                }
                                onRejected: logPlace.active = false
                            }
                            onLoaded: {
                                item.selectedFile = Support.placeForLog();
                                item.open();
                            }
                        }
                    }
                    ActionButton {
                        objectName: "report"
                        implicitHeight: 34
                        text: Words.of("settings.report.open")
                        onClicked: Support.report()
                    }
                }
            }
            SettingRow {
                title: Words.of("settings.privacyPage")
                detail: Words.of("settings.privacyPage.detail")
                ActionButton {
                    objectName: "openPrivacy"
                    implicitHeight: 34
                    text: Words.of("settings.privacyPage.open")
                    onClicked: Support.openPrivacy()
                }
            }
            SettingRow {
                title: Words.of("settings.unofficial")
                detail: Words.of("settings.about.detail")
            }
            SettingRow {
                title: Words.of("settings.licence")
                detail: Words.of("settings.licence.detail")
            }
        }
    }
}
