import QtQuick

// Removes something, after it was pressed a second time.
Item {
    id: sure

    property string text
    property bool asking
    signal confirmed()

    implicitWidth: asking ? yes.implicitWidth : 34
    implicitHeight: 34

    IconButton {
        objectName: "sure " + sure.objectName
        visible: !sure.asking
        anchors.centerIn: parent
        enabled: sure.enabled
        drawing: "trash"
        text: sure.text
        onClicked: {
            sure.asking = true;
            yes.forceActiveFocus();
        }
    }
    ActionButton {
        id: yes
        objectName: "yes " + sure.objectName
        visible: sure.asking
        anchors.centerIn: parent
        implicitHeight: 34
        kind: "danger"
        text: Words.of("app.delete")
        onClicked: {
            sure.asking = false;
            sure.confirmed();
        }
        // Whoever turns to something else did not mean it.
        onActiveFocusChanged: if (!activeFocus) sure.asking = false
    }
}
