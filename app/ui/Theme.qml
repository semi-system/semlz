pragma Singleton
import QtQuick

QtObject {
    // "light", "dark", or anything else to follow the system.
    property string choice
    // Changes whenever the display has lost what was drawn, such as with a new driver.
    property bool redrawn
    readonly property bool dark: choice === "dark" || (choice !== "light" && Application.styleHints.colorScheme === Qt.ColorScheme.Dark)

    readonly property color rail: dark ? "#121416" : "#e9ecf0"
    readonly property color sidebar: dark ? "#1e2125" : "#f6f7f9"
    readonly property color window: dark ? "#17191c" : "#ffffff"
    readonly property color card: dark ? "#23272b" : "#ffffff"
    readonly property color field: dark ? "#2a2e33" : "#eceef1"
    readonly property color hover: dark ? "#282c31" : "#eceef1"
    readonly property color selected: dark ? "#2b3a4f" : "#dce9f9"
    readonly property color line: dark ? "#2d3136" : "#e1e4e8"
    readonly property color text: dark ? "#eceef0" : "#1b1d20"
    readonly property color dim: dark ? "#9aa1a9" : "#626970"
    readonly property color accent: dark ? "#5b9cf0" : "#1f6fd6"
    readonly property color accentText: dark ? "#0e1a2b" : "#ffffff"
    readonly property color incoming: dark ? "#272b30" : "#f0f1f3"
    readonly property color outgoing: dark ? "#234a7a" : "#d8e8fc"
    readonly property color warning: dark ? "#e0a84a" : "#8a5a00"
    readonly property color warningBack: dark ? "#332a1a" : "#fff5e0"
    readonly property color error: dark ? "#ef7a7a" : "#c22f2f"
    readonly property color alert: "#d93a3a"
    readonly property var avatars: ["#b4552d", "#5a7d2a", "#23788a", "#4763b8", "#8a4fa3", "#a8456b"]

    readonly property string unnamed: Words.of("person.unnamed")
}
