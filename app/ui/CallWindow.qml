import QtQuick

// A small window of its own, on top of the others, for as long as there is a call. It also comes while the
// application is in the tray, and never takes the keyboard from whatever somebody is doing.
Window {
    id: window

    required property CallController call
    property string theme
    // The part of the display that somebody is looking at which nothing covers. Without it, this display.
    property rect room

    // With a picture of the other side it is larger, in the form of the picture, and can be made any size.
    readonly property size sight: call.sight.width > 0 ? call.sight : call.seesPartners ? Qt.size(4, 3) : Qt.size(0, 0)
    // Room below for others who call meanwhile. While nobody was picked, they take the place of everything else.
    readonly property int extra: call.incoming && call.step === CallController.Ringing ? 0 : Math.min(3, call.waiting.length) * 60

    function fit() {
        const sees = sight.width > 0;
        const right = x + width;
        const bottom = y + height;
        const part = sees ? 560 / Math.max(sight.width, sight.height) : 0;
        // Room for the limits first, or the size would be refused.
        minimumWidth = 0;
        minimumHeight = 0;
        maximumWidth = 16777215;
        maximumHeight = 16777215;
        width = sees ? Math.max(320, Math.round(sight.width * part)) : 320;
        height = sees ? Math.max(300, Math.round(sight.height * part)) : 380 + extra;
        minimumWidth = 320;
        minimumHeight = 300;
        if (!sees) {
            maximumWidth = width;
            minimumHeight = height;
            maximumHeight = height;
        }
        // The corner that it stands in stays where it is.
        x = right - width;
        y = bottom - height;
    }

    width: 320
    height: 380
    minimumWidth: 320
    maximumWidth: 320
    minimumHeight: 380
    maximumHeight: 380
    Component.onCompleted: {
        // `desktopAvailableWidth` would be that of all displays together.
        const place = room.width > 0 ? room : Qt.rect(Screen.virtualX, Screen.virtualY, Screen.width, Screen.height - 48);
        x = place.x + place.width - width - 24;
        y = place.y + place.height - height - 24;
        if (sight.width > 0 || extra > 0)
            fit();
    }
    onSightChanged: fit()
    onExtraChanged: if (sight.width <= 0) fit()
    title: Words.of("call.title")
    color: Theme.card
    flags: Qt.Dialog | Qt.WindowStaysOnTopHint | Qt.WindowDoesNotAcceptFocus | Qt.WindowTitleHint | Qt.WindowCloseButtonHint | Qt.CustomizeWindowHint
    visible: true
    onSceneGraphInvalidated: Theme.redrawn = !Theme.redrawn
    onClosing: close => {
        // Somebody else still waits.
        close.accepted = call.waiting.length === 0;
        call.busy ? call.hangUp() : call.dismiss();
    }
    Binding {
        target: Theme
        property: "choice"
        value: window.theme || Preferences.theme
    }

    CallPanel {
        anchors.fill: parent
        call: window.call
    }
}
