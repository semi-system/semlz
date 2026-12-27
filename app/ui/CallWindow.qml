import QtQuick

// A small window of its own, on top of the others, for as long as there is a call. It also comes while the
// application is in the tray, and never takes the keyboard from whatever somebody is doing.
Window {
    id: window

    required property CallController call
    property string theme

    // With a picture of the other side it is larger, in the form of the picture, and can be made any size.
    readonly property size sight: call.sight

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
        height = sees ? Math.max(300, Math.round(sight.height * part)) : 380;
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
        x = Screen.virtualX + Screen.desktopAvailableWidth - width - 24;
        y = Screen.virtualY + Screen.desktopAvailableHeight - height - 48;
        if (sight.width > 0)
            fit();
    }
    onSightChanged: fit()
    title: Words.of("call.title")
    color: Theme.card
    flags: Qt.Dialog | Qt.WindowStaysOnTopHint | Qt.WindowDoesNotAcceptFocus | Qt.WindowTitleHint | Qt.WindowCloseButtonHint | Qt.CustomizeWindowHint
    visible: true
    onClosing: call.busy ? call.hangUp() : call.dismiss()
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
