import QtQuick
import QtQuick.Controls.Basic

// For `ScrollBar.vertical`, with a wheel that glides.
ScrollBar {
    id: bar

    onPressedChanged: if (pressed) wheel.item?.stop()

    Loader {
        id: wheel
        active: bar.parent instanceof Flickable
        sourceComponent: Glide {
            view: bar.parent
            onRunningChanged: bar.active = running || bar.hovered || bar.pressed
        }
    }
}
