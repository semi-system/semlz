import QtQuick
import QtQuick.Controls.Basic

// A menu of its own. For the form of `actions` see MenuList.
Popup {
    id: menu

    property alias actions: list.actions

    padding: 0
    focus: true
    background: null
    contentItem: MenuList {
        id: list
        onFinished: menu.close()
    }
}
