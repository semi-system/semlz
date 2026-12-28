import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: view
    objectName: "loginPage"

    required property LoginController login
    // The account to sign in again, if there is one, and its name.
    property string renew
    property string renewName
    property bool canGoBack
    property bool keysInFile
    property string mode: "code"
    // Whether all of it is there.
    property bool begun
    signal back()

    // How long the phone may take before something seems to be wrong.
    property int patienceMs: 25000

    readonly property bool byCode: mode === "code"
    readonly property bool busy: login.state === LoginController.Requesting

    color: Theme.window

    function show(newMode) {
        if (newMode === mode)
            return;
        mode = newMode;
        forgotten = false;
        login.cancel();
        password.clear();
        if (byCode)
            login.startCode(renew);
        else
            phone.forceActiveFocus();
    }
    readonly property bool reading: login.state === LoginController.Letters
    // Whether a new password is to be set instead, and what is asked for then: "phone", "code" or "password".
    property bool forgotten: false
    property string step: "phone"
    readonly property bool choosing: forgotten && step === "password"
    function forget(so) {
        login.cancel();
        forgotten = so;
        step = "phone";
        password.clear();
        code.clear();
        (phone.text ? (so ? submitButton : password) : phone).forceActiveFocus();
    }
    // What the service wants of a new password.
    function isGood(text) {
        const isLetter = sign => sign.toLowerCase() !== sign.toUpperCase();
        const signs = [...text.trim()];
        return signs.length >= 6 && signs.length <= 32 && signs.some(isLetter) && signs.some(sign => sign !== " " && !isLetter(sign));
    }
    function submit() {
        if (!submitButton.enabled)
            return;
        if (reading)
            login.answer(letters.text);
        else if (!forgotten)
            login.startPassword(phone.text, password.text, renew);
        else if (step === "phone")
            login.startReset(phone.text, renew);
        else
            login.answer(step === "code" ? code.text : password.text);
    }
    onReadingChanged: if (reading) letters.forceActiveFocus()
    Connections {
        target: view.login
        // Each time there is another picture.
        function onChanged() {
            if (view.reading)
                letters.clear();
            if (!view.forgotten)
                return;
            if (view.login.state === LoginController.Code) {
                view.step = "code";
                code.forceActiveFocus();
            } else if (view.login.state === LoginController.NewPassword) {
                view.step = "password";
                password.forceActiveFocus();
            } else if (view.login.state === LoginController.Refused || view.login.state === LoginController.Failed) {
                view.step = "phone";
                code.clear();
            }
        }
        function onSecondsLeftChanged() {
            if (view.reading && view.login.secondsLeft === 0)
                view.login.answer("");
        }
    }
    function clock(seconds) {
        return Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0");
    }
    readonly property string problem: {
        if (login.state === LoginController.Limited)
            return login.secondsLeft > 0 ? Words.of("login.problem.limited", { time: clock(login.secondsLeft) }) : Words.of("login.problem.limitOver");
        if (reading)
            return login.codeChanged ? Words.of("login.letters.wrong") : "";
        if (login.state === LoginController.Code)
            return login.serverCode ? Words.of("login.problem.code", { code: login.serverCode }) : "";
        if (login.state === LoginController.NewPassword)
            return login.serverCode ? Words.of("login.problem.newPassword", { code: login.serverCode }) : "";
        if (login.state === LoginController.Refused && forgotten) {
            switch (login.serverCode) {
            case 18013:
                return Words.of("login.problem.noNumber");
            case 18036:
                return Words.of("login.problem.question");
            case 18052:
            case 18053:
            case 18055:
                return Words.of("login.problem.resetOver");
            }
        }
        if (login.state === LoginController.Refused && byCode)
            return Words.of("login.problem.noCode", { code: login.serverCode });
        if (login.state === LoginController.Refused) {
            switch (login.serverCode) {
            case 0:
                return Words.of("login.problem.verify");
            case 18013: // No such number.
            case 18017:
            case 18058:
                return Words.of("login.problem.password");
            case 18040:
                return Words.of("login.problem.noPassword");
            case 18007:
            case 18014:
                return Words.of("login.problem.locked");
            case 18012:
            case 18028:
            case 18037:
                return Words.of("login.problem.tooOften");
            case 18023: // Letters in a picture are to be read,
            case 18027:
            case 18029:
            case 18036: // a question is to be answered,
            case 18070: // or something is to be confirmed on the phone.
            case 18071:
            case 18077:
                return Words.of("login.problem.verify");
            case 18022:
            case 18025:
            case 18060:
            case 18072:
                return Words.of("login.problem.outdated");
            default:
                return Words.of("login.problem.refused", { code: login.serverCode });
            }
        }
        if (login.state !== LoginController.Failed)
            return "";
        switch (login.error) {
        case LoginController.Network:
            return Words.of("login.problem.network");
        case LoginController.Timeout:
            return Words.of("login.problem.timeout");
        case LoginController.RateLimited:
            return Words.of("login.problem.tooOften");
        case LoginController.WrongAccount:
            return renewName ? Words.of("login.problem.otherAccount", { name: renewName }) : Words.of("login.problem.notOldAccount");
        case LoginController.Unavailable:
            return Words.of("login.problem.unreadable");
        default:
            return Words.of("login.problem.other");
        }
    }

    Component.onCompleted: {
        begun = true;
        if (byCode && login.state === LoginController.Idle)
            login.startCode(renew);
    }
    Component.onDestruction: login.cancel()

    Rectangle {
        id: side
        width: 232
        height: parent.height
        color: Theme.sidebar

        Text {
            x: 24
            y: 28
            text: Application.displayName
            textFormat: Text.PlainText
            color: Theme.text
            font { pixelSize: 24; weight: Font.Bold }
        }
        Text {
            x: 24
            y: 62
            text: Words.of("login.with")
            color: Theme.dim
            font.pixelSize: 13
        }
        Column {
            x: 12
            y: 96
            spacing: 6

            Repeater {
                model: [{ mode: "code", icon: "code", title: Words.of("login.code"), hint: Words.of("login.codeHint") },
                        { mode: "password", icon: "phone", title: Words.of("login.phone"), hint: Words.of("login.phoneHint") }]

                AbstractButton {
                    id: choice
                    required property var modelData
                    readonly property bool chosen: view.mode === modelData.mode

                    objectName: "mode-" + modelData.mode
                    text: modelData.title
                    width: 208
                    height: 58
                    onClicked: view.show(modelData.mode)

                    background: Rectangle {
                        radius: 10
                        color: choice.chosen ? Theme.selected : choice.hovered ? Theme.hover : "transparent"
                        border { width: choice.visualFocus ? 2 : 0; color: Theme.accent }
                    }
                    Icon {
                        x: 14
                        anchors.verticalCenter: parent.verticalCenter
                        name: choice.modelData.icon
                        color: choice.chosen ? Theme.accent : Theme.dim
                    }
                    Text {
                        x: 48
                        y: 10
                        text: choice.modelData.title
                        color: Theme.text
                        font { pixelSize: 15; weight: choice.chosen ? Font.DemiBold : Font.Normal }
                    }
                    Text {
                        x: 48
                        y: 32
                        text: choice.modelData.hint
                        color: Theme.dim
                        font.pixelSize: 12
                    }
                }
            }
        }
        LanguageButton {
            x: 14
            anchors { bottom: parent.bottom; bottomMargin: view.canGoBack ? 64 : 18 }
            kind: "link"
            above: true
        }
        ActionButton {
            visible: view.canGoBack
            objectName: "back"
            x: 14
            anchors { bottom: parent.bottom; bottomMargin: 18 }
            kind: "link"
            text: Words.of("login.back")
            onClicked: view.back()
        }
        Rectangle {
            anchors.right: parent.right
            width: 1
            height: parent.height
            color: Theme.line
        }
    }

    Item {
        anchors { left: side.right; right: parent.right; top: parent.top; bottom: warning.top }

        Column {
            objectName: "codePage"
            visible: view.byCode
            anchors.centerIn: parent
            spacing: 18

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(implicitWidth, 420)
                elide: Text.ElideRight
                text: view.login.state === LoginController.WaitingConfirm ? view.login.scannedName ? Words.of("login.hello", { name: view.login.scannedName }) : Words.of("login.helloYou")
                      : view.login.state === LoginController.CodeEnded ? Words.of("login.codeEnded") : Words.of("login.scan")
                textFormat: Text.PlainText
                color: Theme.text
                font { pixelSize: 22; weight: Font.DemiBold }
            }
            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 238
                height: 238
                radius: 16
                // Codes are dark on light. Phones have trouble with the reverse.
                color: codeToScan.visible ? "#ffffff" : Theme.field
                border { width: codeToScan.visible && !Theme.dark ? 1 : 0; color: Theme.line }

                Image {
                    id: codeToScan
                    objectName: "code"
                    anchors { fill: parent; margins: 14 }
                    visible: view.login.state === LoginController.WaitingScan
                    source: view.login.codeImage
                    fillMode: Image.PreserveAspectFit
                    smooth: false
                }
                Avatar {
                    anchors.centerIn: parent
                    visible: view.login.state === LoginController.WaitingConfirm
                    width: 96
                    height: 96
                    name: view.login.scannedName
                    color: scannedFace.status === Image.Ready ? "transparent" : Theme.avatars[Names.tint(name, Theme.avatars.length)]

                    Image {
                        id: scannedFace
                        objectName: "scannedFace"
                        anchors.fill: parent
                        visible: status === Image.Ready
                        source: view.login.scannedFace
                        sourceSize: Qt.size(width * Screen.devicePixelRatio, height * Screen.devicePixelRatio)
                    }
                }
                BusyIndicator {
                    anchors.centerIn: parent
                    running: view.busy && view.byCode
                    palette.dark: Theme.accent
                }
                ActionButton {
                    objectName: "newCode"
                    anchors.centerIn: parent
                    visible: [LoginController.CodeEnded, LoginController.Failed, LoginController.Refused].includes(view.login.state)
                             || (view.login.state === LoginController.Limited && view.login.secondsLeft === 0)
                    kind: "main"
                    text: view.login.state === LoginController.CodeEnded ? Words.of("login.newCode") : Words.of("app.retry")
                    onClicked: view.login.startCode(view.renew)
                }
            }
            Text {
                objectName: "codeHint"
                anchors.horizontalCenter: parent.horizontalCenter
                width: 380
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: view.problem || (view.login.state === LoginController.WaitingConfirm ? Words.of("login.confirmOnPhone")
                      : view.login.state === LoginController.CodeEnded ? Words.of("login.codeIsShort") : view.login.codeChanged ? Words.of("login.codeChanged") : Words.of("login.howToScan"))
                textFormat: Text.PlainText
                color: view.problem ? Theme.error : view.login.codeChanged && codeToScan.visible ? Theme.warning : Theme.text
                font { pixelSize: 15; weight: view.login.codeChanged && codeToScan.visible ? Font.DemiBold : Font.Normal }
            }
            // The page on the phone may never come. Nothing tells us, so all that can be done is to say it.
            Timer {
                id: patience
                interval: view.patienceMs
                running: view.byCode && view.login.state === LoginController.WaitingConfirm
                onRunningChanged: if (running) stuck.shown = false
                onTriggered: stuck.shown = true
            }
            Column {
                id: stuck
                property bool shown: false
                visible: shown && view.login.state === LoginController.WaitingConfirm
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: 6

                Text {
                    objectName: "stuckHint"
                    width: 380
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    text: Words.of("login.stuck")
                    textFormat: Text.PlainText
                    lineHeight: 1.2
                    color: Theme.dim
                    font.pixelSize: 13
                }
                ActionButton {
                    objectName: "codeAfterAll"
                    anchors.horizontalCenter: parent.horizontalCenter
                    kind: "link"
                    text: Words.of("login.newCode")
                    onClicked: view.login.startCode(view.renew)
                }
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                visible: !stuck.visible
                opacity: view.login.state === LoginController.WaitingScan ? 1 : 0
                text: Words.of("login.codeEnds", { time: view.clock(view.login.secondsLeft) })
                color: Theme.dim
                font.pixelSize: 13
            }
        }

        Column {
            objectName: "passwordPage"
            visible: !view.byCode
            anchors.centerIn: parent
            width: 340
            spacing: 8

            Text {
                text: Words.of(view.forgotten ? "login.reset" : "login.withPhone")
                color: Theme.text
                bottomPadding: 12
                font { pixelSize: 22; weight: Font.DemiBold }
            }
            Text { text: Words.of("login.phone"); color: Theme.dim; font.pixelSize: 13 }
            TextInputField {
                id: phone
                objectName: "phone"
                width: parent.width
                enabled: !view.busy && !view.reading && (!view.forgotten || view.step === "phone")
                placeholderText: "0912 345 678"
                inputMethodHints: Qt.ImhDialableCharactersOnly
                Accessible.name: Words.of("login.phone")
                onAccepted: view.forgotten ? view.submit() : password.forceActiveFocus()
            }
            Text {
                objectName: "howToGetCode"
                visible: view.forgotten && view.step === "code"
                width: parent.width
                topPadding: 6
                text: Words.of("login.reset.howTo")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                lineHeight: 1.2
                color: Theme.text
                font.pixelSize: 14
            }
            TextInputField {
                id: code
                objectName: "resetCode"
                visible: view.forgotten && view.step === "code"
                width: parent.width
                enabled: !view.busy
                wrong: view.login.state === LoginController.Code && view.login.serverCode !== 0
                maximumLength: 12
                placeholderText: Words.of("login.reset.code")
                inputMethodHints: Qt.ImhDigitsOnly
                Accessible.name: placeholderText
                onAccepted: view.submit()
            }
            Text {
                visible: password.visible
                width: parent.width
                text: Words.of(view.choosing ? "login.reset.new" : "login.password")
                wrapMode: Text.Wrap
                color: Theme.dim
                topPadding: 6
                font.pixelSize: 13
            }
            TextInputField {
                id: password
                objectName: "password"
                visible: !view.forgotten || view.choosing
                width: parent.width
                rightPadding: 64
                enabled: !view.busy && !view.reading
                wrong: view.login.state === LoginController.Refused || view.choosing && view.login.serverCode !== 0
                echoMode: reveal.checked ? TextInput.Normal : TextInput.Password
                inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                Accessible.name: Words.of("login.password")
                onAccepted: view.submit()

                ActionButton {
                    id: reveal
                    anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    kind: "link"
                    checkable: true
                    focusPolicy: Qt.NoFocus
                    text: checked ? Words.of("app.hide") : Words.of("app.show")
                }
            }
            ActionButton {
                objectName: "forgot"
                visible: !view.forgotten && !view.reading
                enabled: !view.busy
                kind: "link"
                text: Words.of("login.forgot")
                onClicked: view.forget(true)
            }
            Text {
                visible: view.reading
                width: parent.width
                topPadding: 6
                text: Words.of("login.letters")
                wrapMode: Text.Wrap
                color: Theme.dim
                font.pixelSize: 13
            }
            Rectangle {
                visible: view.reading
                width: parent.width
                height: 85
                radius: 10
                color: "#ffffff"

                Image {
                    objectName: "lettersPicture"
                    anchors { fill: parent; margins: 4 }
                    source: view.reading ? view.login.codeImage : ""
                    fillMode: Image.PreserveAspectFit
                    Accessible.name: Words.of("login.letters")
                }
            }
            TextInputField {
                id: letters
                objectName: "letters"
                visible: view.reading
                width: parent.width
                rightPadding: 110
                wrong: view.login.codeChanged
                maximumLength: 20
                inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
                Accessible.name: Words.of("login.letters")
                onAccepted: view.submit()

                ActionButton {
                    objectName: "otherLetters"
                    anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
                    kind: "link"
                    focusPolicy: Qt.NoFocus
                    text: Words.of("login.letters.other")
                    onClicked: view.login.answer("")
                }
            }
            Text {
                objectName: "passwordProblem"
                width: parent.width
                visible: text !== ""
                text: view.problem
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Theme.error
                font.pixelSize: 13
            }
            Item { width: 1; height: 6 }
            ActionButton {
                id: submitButton
                objectName: "submit"
                width: parent.width
                implicitHeight: 46
                kind: "main"
                enabled: view.reading ? letters.text.trim() !== "" : !view.busy && phone.text.replace(/\D/g, "").length >= 9
                         && !(view.login.state === LoginController.Limited && view.login.secondsLeft > 0)
                         && (!view.forgotten ? password.text !== "" : view.step === "phone" || (view.step === "code" ? code.text.trim() !== "" : view.isGood(password.text)))
                text: view.busy ? Words.of(view.forgotten ? "login.reset.busy" : "login.signingIn")
                                : Words.of(!view.forgotten ? "login.signIn" : view.choosing ? "login.reset.save" : "login.reset.next")
                onClicked: view.submit()
            }
            ActionButton {
                objectName: "remembered"
                visible: view.forgotten
                kind: "link"
                text: Words.of("login.reset.back")
                onClicked: view.forget(false)
            }
            Text {
                width: parent.width
                visible: !view.forgotten || view.choosing
                topPadding: 8
                text: Words.of("login.passwordNote")
                wrapMode: Text.Wrap
                lineHeight: 1.2
                color: Theme.dim
                font.pixelSize: 13
            }
        }
    }

    Rectangle {
        id: warning
        anchors { left: side.right; right: parent.right; bottom: parent.bottom; margins: 24 }
        height: warningText.implicitHeight + 28
        radius: 10
        color: Theme.warningBack

        Icon {
            x: 16
            anchors.verticalCenter: parent.verticalCenter
            name: "warning"
            color: Theme.warning
        }
        Text {
            id: warningText
            anchors { left: parent.left; leftMargin: 50; right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
            text: Words.of("login.warning")
                  + (view.keysInFile ? " " + Words.of("login.keyInFile") : "")
            wrapMode: Text.Wrap
            lineHeight: 1.2
            color: Theme.text
            font.pixelSize: 13
        }
    }
}
