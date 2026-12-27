import QtQuick

// Removes something, after it was pressed a second time.
Item {
    id: sure

    property string text
    property string drawing: "trash"
    property string sureText: Words.of("app.delete")
    property bool asking
    signal confirmed()

    implicitWidth: asking ? yes.implicitWidth : 34
    implicitHeight: 34

    IconButton {
        objectName: "sure " + sure.objectName
        visible: !sure.asking
        anchors.centerIn: parent
        enabled: sure.enabled
        drawing: sure.drawing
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
        text: sure.sureText
        onClicked: {
            sure.asking = false;
            sure.confirmed();
        }
        // Whoever turns to something else did not mean it.
        onActiveFocusChanged: if (!activeFocus) sure.asking = false
    }
}
