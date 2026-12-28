import QtQuick

// Says which language there is, and offers the others.
ActionButton {
    id: button

    property bool above
    readonly property string system: Words.of("settings.language.system")

    objectName: "language"
    text: Preferences.language === "" ? system : (Language.available.find(one => one.code === Language.code)?.name ?? Language.code)
    onPressed: turn.press()
    onClicked: if (turn.opens()) menu.open()

    Turn { id: turn; open: menu.visible }

    PopupMenu {
        id: menu
        objectName: "languages"
        y: button.above ? -height - 6 : button.height + 6
        x: button.above ? 0 : button.width - width
        actions: [{ code: "", name: button.system }].concat(Language.available).map(one => ({
            name: "language " + one.code, icon: "globe", text: one.name, ticked: Preferences.language === one.code,
            run: () => Preferences.language = one.code
        }))
    }
}
