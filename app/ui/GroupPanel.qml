import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs

// Beside the messages of a group: who is in it, how it is set, and the way out.
Rectangle {
    id: panel

    required property Groups groups
    readonly property var group: groups.group
    readonly property bool known: group.id !== undefined
    readonly property bool owns: group.role === Groups.Owner
    property bool renaming
    signal closeChosen()
    signal personChosen(string id)
    signal addChosen()
    signal textCopied(string text)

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

    objectName: "groupPanel"
    color: Theme.window

    component Heading: Text {
        leftPadding: 18
        height: 36
        verticalAlignment: Text.AlignVCenter
        color: Theme.dim
        font { pixelSize: 13; weight: Font.DemiBold }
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
        Text {
            x: 18
            height: parent.height
            verticalAlignment: Text.AlignVCenter
            text: Words.of("group.title")
            color: Theme.text
            font { pixelSize: 16; weight: Font.DemiBold }
        }
        IconButton {
            objectName: "closeGroup"
            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
            drawing: "close"
            text: Words.of("app.close")
            onClicked: panel.closeChosen()
        }
    }
    Text {
        anchors.centerIn: parent
        width: parent.width - 40
        visible: !panel.known
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: Words.of(panel.groups.loading ? "app.loading" : "group.unknown")
        color: Theme.dim
        font.pixelSize: 14
    }
    ListView {
        id: list
        objectName: "members"
        visible: panel.known
        anchors { left: parent.left; right: parent.right; top: top.bottom; bottom: parent.bottom }
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}
        model: panel.groups.members

        header: Column {
            width: ListView.view.width
            bottomPadding: 4

            Item {
                width: parent.width
                height: 112
                Avatar {
                    id: face
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: 72
                    height: 72
                    name: panel.group.name ?? ""
                    source: panel.group.avatar ?? ""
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
                        pictures.active = true;
                        pictures.item.open();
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
                        text: panel.group.name ?? ""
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

            Heading {
                visible: panel.group.link !== "" || (panel.group.manages ?? false)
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

            Heading { text: Words.of("group.members", { count: panel.group.total ?? 0 }) }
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
                onClicked: {
                    menu.member = member.modelData;
                    menu.parent = this;
                    menu.open();
                }
            }
        }
        footer: Column {
            width: ListView.view.width
            topPadding: 10
            bottomPadding: 18

            Heading {
                visible: panel.group.manages ?? false
                text: Words.of("group.settings")
            }
            Repeater {
                model: panel.group.manages ? panel.settings : []
                Item {
                    id: choice
                    required property var modelData
                    width: parent.width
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
            }
            ActionButton {
                objectName: "leaveGroup"
                x: 10
                kind: "link"
                text: Words.of("group.leave")
                enabled: !panel.groups.busy
                onClicked: leaving.active = true
            }
            ActionButton {
                objectName: "dissolveGroup"
                visible: panel.owns
                x: 10
                kind: "link"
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
        id: pictures
        active: false
        sourceComponent: FileDialog {
            title: Words.of("group.changePicture")
            nameFilters: [Words.of("files.pictures") + " (*.jpg *.jpeg *.png *.webp)"]
            onAccepted: {
                panel.groups.setPicture(selectedFile);
                pictures.active = false;
            }
            onRejected: pictures.active = false
        }
    }
}
