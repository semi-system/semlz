import QtQuick

// A small window of its own, on top of the others, for as long as there is a call. It also comes while the
// application is in the tray, and never takes the keyboard from whatever somebody is doing.
Window {
    id: window

    required property CallController call
    property string theme

    width: 320
    height: 380
    minimumWidth: width
    maximumWidth: width
    minimumHeight: height
    maximumHeight: height
    x: Screen.virtualX + Screen.desktopAvailableWidth - width - 24
    y: Screen.virtualY + Screen.desktopAvailableHeight - height - 48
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
