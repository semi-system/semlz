import QtQuick
import QtQuick.Controls.Basic

// Who calls or is called, how it goes, and what can be done about it.
Rectangle {
    id: panel

    required property CallController call
    readonly property bool asked: call.incoming && call.step === CallController.Ringing
    // Several call, and nobody was picked yet.
    readonly property bool choosing: asked && call.waiting.length > 0
    // Whether there is a picture of the other side.
    readonly property bool sees: call.sight.width > 0 || call.seesPartners
    readonly property color ink: sees ? "#ffffff" : Theme.text
    // Whether they see us, or a screen, or soon will.
    readonly property bool shows: call.showing === CallController.On || call.showing === CallController.Preparing
    readonly property bool talks: call.step === CallController.Talking || call.step === CallController.Connecting
    // Whether it was said that the other side is not told of a recording.
    property bool warns

    function tape() {
        if (call.taping)
            return call.tape(false);
        if (!Preferences.knowsTaping && !warns) {
            warns = true;
            return;
        }
        warns = false;
        Preferences.knowsTaping = true;
        call.tape(true);
    }

    implicitWidth: 320
    implicitHeight: 380
    color: sees ? "#000000" : Theme.card

    component Round: AbstractButton {
        id: round
        property string drawing
        property color fill: Theme.field
        property color ink: Theme.text
        property bool turned
        // Cannot be used now. It still tells why, which a disabled button would not.
        property bool barred
        width: panel.asked ? 60 : 44
        height: width
        background: Rectangle {
            radius: width / 2
            color: round.fill
            opacity: round.barred ? 0.45 : round.down ? 0.75 : 1
            border { width: round.visualFocus ? 2 : 0; color: Theme.text }
        }
        ToolTip.visible: hovered
        ToolTip.delay: 600
        ToolTip.text: text
        HoverHandler { cursorShape: round.barred ? Qt.ForbiddenCursor : Qt.PointingHandCursor }
        Icon {
            anchors.centerIn: parent
            opacity: round.barred ? 0.45 : 1
            name: round.drawing
            size: 26
            color: round.ink
            // The receiver as it lies.
            rotation: round.turned ? 135 : 0
        }
    }

    CallPicture {
        id: picture
        objectName: "callPicture"
        readonly property real part: Math.min(panel.width / Math.max(1, panel.call.sight.width), panel.height / Math.max(1, panel.call.sight.height))
        call: panel.call
        visible: panel.call.sight.width > 0
        anchors.centerIn: parent
        width: panel.call.sight.width * part
        height: panel.call.sight.height * part
    }
    // Everybody in a group, side by side as soon as one of them is seen.
    Grid {
        id: faces
        objectName: "callFaces"
        readonly property var all: panel.call.seesPartners ? panel.call.partners : []
        anchors.fill: parent
        columns: all.length < 2 ? 1 : 2
        spacing: 2

        Repeater {
            model: faces.all.length

            Rectangle {
                id: tile
                required property int index
                // Those who are there stay the same while their numbers are, so that no picture begins anew.
                readonly property var one: faces.all[index] ?? { partner: 0, name: "", avatar: "", silent: false, sight: Qt.size(0, 0) }
                readonly property real part: Math.min(width / Math.max(1, one.sight.width), height / Math.max(1, one.sight.height))
                width: (faces.width - (faces.columns - 1) * faces.spacing) / faces.columns
                height: (faces.height - (Math.ceil(faces.all.length / faces.columns) - 1) * faces.spacing) / Math.ceil(faces.all.length / faces.columns)
                color: "#16191d"

                CallPicture {
                    objectName: "face " + tile.one.partner
                    call: panel.call
                    partner: tile.one.partner
                    visible: tile.one.sight.width > 0
                    anchors.centerIn: parent
                    width: tile.one.sight.width * tile.part
                    height: tile.one.sight.height * tile.part
                }
                Avatar {
                    visible: tile.one.sight.width <= 0
                    anchors.centerIn: parent
                    width: Math.min(84, tile.height / 2.5)
                    height: width
                    name: tile.one.name
                    source: tile.one.avatar
                }
                Rectangle {
                    anchors { left: parent.left; bottom: parent.bottom; margins: 8; bottomMargin: tile.index >= faces.all.length - faces.columns ? 74 : 8 }
                    width: Math.min(parent.width - 16, label.implicitWidth + (tile.one.silent ? 34 : 16))
                    height: 24
                    radius: 12
                    color: "#90000000"

                    Icon {
                        visible: tile.one.silent
                        x: 8
                        anchors.verticalCenter: parent.verticalCenter
                        name: "microphoneOff"
                        size: 14
                        color: "#ffffff"
                    }
                    Text {
                        id: label
                        anchors { left: parent.left; leftMargin: tile.one.silent ? 26 : 8; right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                        text: tile.one.name
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: "#ffffff"
                        font.pixelSize: 12
                    }
                }
            }
        }
    }
    Rectangle {
        visible: panel.call.ownSight.width > 0
        anchors { right: parent.right; top: parent.top; margins: 12 }
        width: Math.max(84, panel.width / 4.5)
        height: width * panel.call.ownSight.height / Math.max(1, panel.call.ownSight.width)
        color: "#000000"
        border { width: 1; color: "#60ffffff" }
        z: 1

        CallPicture {
            objectName: "ownPicture"
            anchors { fill: parent; margins: 1 }
            call: panel.call
            own: true
        }
    }
    // So that one can read what stands on the picture.
    Rectangle {
        visible: panel.sees
        width: parent.width
        height: 90
        gradient: Gradient {
            GradientStop { position: 0; color: "#a0000000" }
            GradientStop { position: 1; color: "transparent" }
        }
    }
    Column {
        anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: panel.sees ? 14 : 44; margins: 24 }
        spacing: panel.sees ? 2 : 12
        visible: !panel.choosing

        Item {
            visible: !panel.sees
            width: parent.width
            height: 110

            // Grows with the voice on this side, so that one sees that the microphone hears.
            Rectangle {
                anchors.centerIn: parent
                width: 96 + 34 * Math.min(1, panel.call.level * 2)
                height: width
                radius: width / 2
                visible: panel.call.step === CallController.Talking && !panel.call.muted && !panel.call.held
                color: Theme.accent
                opacity: 0.22
                Behavior on width { NumberAnimation { duration: 90 } }
            }
            Avatar {
                anchors.centerIn: parent
                width: 96
                height: 96
                name: panel.call.name || Theme.unnamed
                source: panel.call.avatar
            }
        }
        Text {
            objectName: "callName"
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: panel.call.name || Words.of(panel.call.discreet ? "call.someone" : "person.unnamed")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: panel.ink
            font { pixelSize: 20; weight: Font.DemiBold }
        }
        Text {
            objectName: "callStatus"
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            text: panel.call.status
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: panel.sees ? "#e0ffffff" : Theme.dim
            font.pixelSize: 15
        }
        Text {
            objectName: "callUnseen"
            width: parent.width
            visible: panel.call.video && panel.asked
            horizontalAlignment: Text.AlignHCenter
            text: Words.of("call.unseen")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.dim
            font.pixelSize: 13
        }
        Text {
            objectName: "callOthers"
            width: parent.width
            visible: text !== "" && !panel.sees
            horizontalAlignment: Text.AlignHCenter
            text: panel.call.couldNotAdd ? Words.of("call.group.notAdded") : panel.call.others
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 3
            elide: Text.ElideRight
            color: Theme.dim
            font.pixelSize: 13
        }
        Text {
            objectName: "callHint"
            width: parent.width
            visible: text !== ""
            horizontalAlignment: Text.AlignHCenter
            text: panel.warns ? Words.of("call.tape.warning")
                  : panel.call.tapeFailed ? Words.of("call.tape.failed")
                  : panel.call.taping ? Words.of("call.tape.going", { time: panel.call.tapeTime })
                  : panel.call.showing === CallController.Preparing ? Words.of(panel.call.showsScreen ? "call.screen.preparing" : "call.show.preparing")
                  : panel.call.showing === CallController.NoScreen ? Words.of("call.screen.none")
                  : panel.call.showing === CallController.NoCamera ? Words.of("call.show.noCamera")
                  : panel.call.showing === CallController.NoCoder ? Words.of(Preferences.openH264 ? "call.show.noCoder" : "call.show.off")
                  : panel.call.tapeName !== "" ? Words.of("call.tape.done", { name: panel.call.tapeName })
                  : ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 4
            elide: Text.ElideRight
            color: panel.call.tapeFailed || panel.call.taping || panel.warns ? (panel.sees ? "#ff9b94" : Theme.error) : panel.sees ? "#e0ffffff" : Theme.dim
            font.pixelSize: 13

            TapHandler {
                enabled: panel.call.tapeName !== "" && !panel.call.taping
                onTapped: panel.call.openTape()
            }
        }
        Text {
            objectName: "callSilent"
            width: parent.width
            visible: panel.call.silentThere && panel.call.step === CallController.Talking
            horizontalAlignment: Text.AlignHCenter
            text: Words.of("call.silentThere")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: panel.sees ? "#e0ffffff" : Theme.dim
            font.pixelSize: 13
        }
        Text {
            objectName: "callWeak"
            width: parent.width
            visible: panel.call.weak
            horizontalAlignment: Text.AlignHCenter
            text: Words.of("call.weak")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.error
            font.pixelSize: 13
        }
    }
    Text {
        id: many
        objectName: "callWaitingTitle"
        visible: panel.choosing
        anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: 24 }
        horizontalAlignment: Text.AlignHCenter
        text: Words.of("call.waiting.title", { count: panel.call.waiting.length })
        color: Theme.text
        font { pixelSize: 18; weight: Font.DemiBold }
    }
    // Who else calls, or everybody as long as nobody was picked.
    ListView {
        id: waiting
        objectName: "callWaiting"
        readonly property int row: 60
        visible: count > 0
        width: parent.width
        y: panel.choosing ? many.y + many.height + 12 : buttons.y - height - 12
        height: panel.choosing ? parent.height - many.y - many.height - 24 : Math.min(count, 3) * row
        // Only how many: the list is made anew every second, and a row must not go while somebody presses it.
        model: panel.call.waiting.length
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: SmoothBar {}

        delegate: Item {
            id: caller
            required property int index
            readonly property var modelData: panel.call.waiting[index] ?? { number: 0, name: "", avatar: "", info: "" }
            width: ListView.view.width
            height: waiting.row

            Rectangle {
                anchors { fill: parent; leftMargin: 10; rightMargin: 10; topMargin: 2; bottomMargin: 2 }
                radius: 12
                color: Theme.field
            }
            Avatar {
                id: face
                anchors { left: parent.left; leftMargin: 18; verticalCenter: parent.verticalCenter }
                width: 38
                height: 38
                name: caller.modelData.name
                source: caller.modelData.avatar
            }
            Column {
                anchors { left: face.right; leftMargin: 10; right: no.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                spacing: 2

                Text {
                    objectName: "callerName"
                    width: parent.width
                    text: caller.modelData.name
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.text
                    font { pixelSize: 14; weight: Font.DemiBold }
                }
                Text {
                    objectName: "callerInfo"
                    width: parent.width
                    text: caller.modelData.info
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.dim
                    font.pixelSize: 12
                }
            }
            Round {
                id: no
                objectName: "decline " + caller.modelData.number
                anchors { right: yes.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                width: 36
                drawing: "call"
                turned: true
                fill: Theme.alert
                ink: "#ffffff"
                text: Words.of("call.decline")
                onClicked: panel.call.decline(caller.modelData.number)
            }
            Round {
                id: yes
                objectName: "pick " + caller.modelData.number
                anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
                width: 36
                drawing: "call"
                fill: "#1f8a4c"
                ink: "#ffffff"
                text: Words.of(panel.choosing || !panel.call.busy ? "call.accept" : "call.waiting.switch")
                onClicked: panel.call.pick(caller.modelData.number)
            }
        }
    }
    // Who else can be asked in, one after the other.
    Rectangle {
        id: more
        property bool wanted
        visible: wanted && panel.talks && panel.call.absent.length > 0
        anchors { left: parent.left; right: parent.right; top: parent.top; bottom: buttons.top; bottomMargin: 12 }
        color: Theme.card
        z: 2

        Text {
            id: moreTitle
            width: parent.width
            height: 52
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            text: Words.of("call.group.add")
            color: Theme.text
            font { pixelSize: 16; weight: Font.DemiBold }
        }
        ListView {
            anchors { left: parent.left; right: parent.right; top: moreTitle.bottom; bottom: parent.bottom }
            model: panel.call.absent.length // See above.
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: SmoothBar {}

            delegate: AbstractButton {
                id: person
                required property int index
                readonly property var modelData: panel.call.absent[index] ?? { id: "", name: "", avatar: "" }
                objectName: "add " + modelData.id
                width: ListView.view.width
                height: 48
                text: modelData.name
                onClicked: {
                    more.wanted = false;
                    panel.call.add(modelData.id);
                }
                background: Rectangle { color: person.hovered || person.visualFocus ? Theme.hover : "transparent" }
                Avatar {
                    x: 16
                    anchors.verticalCenter: parent.verticalCenter
                    width: 34
                    height: 34
                    name: person.text
                    source: person.modelData.avatar
                }
                contentItem: Text {
                    leftPadding: 62
                    rightPadding: 16
                    verticalAlignment: Text.AlignVCenter
                    text: person.text
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: Theme.text
                    font.pixelSize: 14
                }
            }
        }
    }
    Row {
        id: buttons
        anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: panel.sees ? 18 : 34 }
        spacing: panel.asked ? 34 : 8
        visible: panel.call.busy && !panel.choosing

        Round {
            objectName: "callMute"
            visible: !panel.asked
            readonly property bool off: panel.call.muted && !panel.call.deaf
            barred: panel.call.deaf
            drawing: panel.call.muted || panel.call.deaf ? "microphoneOff" : "microphone"
            fill: off ? Theme.text : Theme.field
            ink: off ? Theme.card : Theme.text
            text: Words.of(panel.call.deaf ? "call.deaf" : panel.call.muted ? "call.unmute" : "call.mute")
            onClicked: if (!panel.call.deaf) panel.call.setMuted(!panel.call.muted)
        }
        Round {
            objectName: "callShow"
            readonly property bool shows: panel.shows && !panel.call.showsScreen
            visible: !panel.asked
            drawing: shows ? "camera" : "cameraOff"
            fill: shows ? Theme.text : Theme.field
            ink: shows ? Theme.card : Theme.text
            text: Words.of(shows ? "call.show.stop" : "call.show.start")
            onClicked: panel.call.show(!shows)
        }
        Round {
            id: screenButton
            objectName: "callScreen"
            readonly property bool shows: panel.shows && panel.call.showsScreen
            visible: panel.talks && panel.call.screens.length > 0
            drawing: "screen"
            fill: shows ? Theme.text : Theme.field
            ink: shows ? Theme.card : Theme.text
            text: Words.of(shows ? "call.screen.stop" : "call.screen.start")
            onPressed: turn.press()
            onClicked: {
                if (shows)
                    panel.call.show(false);
                else if (panel.call.screens.length === 1)
                    panel.call.showScreen(0);
                else if (turn.opens())
                    screens.open();
            }

            Turn { id: turn; open: screens.visible }

            PopupMenu {
                id: screens
                x: (screenButton.width - width) / 2
                y: -height - 8
                actions: panel.call.screens.map((name, index) => ({
                    name: "screen " + index, icon: "screen", text: name, run: () => panel.call.showScreen(index)
                }))
            }
        }
        Round {
            objectName: "callHold"
            visible: panel.call.step === CallController.Talking && !panel.call.inGroup
            drawing: panel.call.held ? "play" : "pause"
            fill: panel.call.held ? Theme.text : Theme.field
            ink: panel.call.held ? Theme.card : Theme.text
            text: Words.of(panel.call.held ? "call.goOn" : "call.hold")
            onClicked: panel.call.hold(!panel.call.held)
        }
        Round {
            objectName: "callAdd"
            visible: panel.talks && panel.call.absent.length > 0
            drawing: "add"
            fill: more.visible ? Theme.text : Theme.field
            ink: more.visible ? Theme.card : Theme.text
            text: Words.of("call.group.add")
            onClicked: more.wanted = !more.wanted
        }
        Round {
            objectName: "callTape"
            visible: panel.talks
            drawing: "record"
            fill: panel.call.taping ? Theme.text : Theme.field
            ink: Theme.alert
            text: Words.of(panel.call.taping ? "call.tape.stop" : panel.warns ? "call.tape.anyway" : "call.tape.start")
            onClicked: panel.tape()
        }
        Round {
            objectName: "callEnd"
            drawing: "call"
            turned: true
            fill: Theme.alert
            ink: "#ffffff"
            text: Words.of(panel.asked ? "call.decline" : "call.hangUp")
            onClicked: panel.call.hangUp()
        }
        Round {
            objectName: "callAccept"
            visible: panel.asked
            drawing: "call"
            fill: "#1f8a4c"
            ink: "#ffffff"
            text: Words.of("call.accept")
            onClicked: panel.call.accept()
        }
        Round {
            objectName: "callAcceptVideo"
            visible: panel.asked && panel.call.video
            drawing: "camera"
            fill: "#1f8a4c"
            ink: "#ffffff"
            text: Words.of("call.acceptVideo")
            onClicked: {
                panel.call.show(true);
                panel.call.accept();
            }
        }
    }
}
