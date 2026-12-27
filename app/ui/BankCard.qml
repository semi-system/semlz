import QtQuick
import QtQuick.Controls.Basic

// An account to send money to, with a code that every banking application in Vietnam reads.
Rectangle {
    id: card

    // `{bank, number, holder, code}` with `code` as a picture, or undefined while it is on its way.
    property var details
    property bool failed
    property real room
    signal copyChosen(string number)
    signal retryChosen()

    implicitWidth: Math.min(room, 340)
    implicitHeight: 190
    radius: 12
    gradient: Gradient {
        orientation: Gradient.Horizontal
        GradientStop { position: 0; color: "#0b5c96" }
        GradientStop { position: 1; color: "#0a4a7d" }
    }

    Text {
        id: bank
        x: 18
        y: 16
        width: parent.width - 36
        text: card.details?.bank ?? Words.of("content.bankAccount")
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: "#ffffff"
        font { pixelSize: 15; weight: Font.DemiBold }
    }
    Text {
        visible: !card.details
        anchors { left: bank.left; bottom: parent.bottom; bottomMargin: 18 }
        text: card.failed ? Words.of("app.retryLoading") : Words.of("app.loading")
        color: "#c9dff0"
        font.pixelSize: 13
        TapHandler { enabled: card.failed; onTapped: card.retryChosen() }
    }
    Column {
        visible: card.details !== undefined
        anchors { left: bank.left; right: code.left; rightMargin: 10; bottom: parent.bottom; bottomMargin: 16 }
        spacing: 3

        Text {
            objectName: "bankNumber"
            width: parent.width
            text: card.details?.number ?? ""
            textFormat: Text.PlainText
            fontSizeMode: Text.HorizontalFit
            minimumPixelSize: 13
            color: "#ffffff"
            font { pixelSize: 20; weight: Font.Bold }
        }
        Text {
            visible: text !== ""
            width: parent.width
            text: card.details?.holder ?? ""
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: "#c9dff0"
            font.pixelSize: 13
        }
        AbstractButton {
            id: copy
            objectName: "copyNumber"
            topPadding: 4
            text: Words.of("bankCard.copy")
            onClicked: card.copyChosen(card.details.number)
            contentItem: Text {
                text: copy.text
                color: "#ffffff"
                font { pixelSize: 13; underline: copy.hovered || copy.visualFocus }
            }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
        }
    }
    Rectangle {
        id: code
        visible: (card.details?.code ?? "") !== ""
        anchors { right: parent.right; rightMargin: 14; bottom: parent.bottom; bottomMargin: 14 }
        width: visible ? 116 : 0
        height: 116
        radius: 8
        color: "#ffffff"

        Image {
            anchors { fill: parent; margins: 2 }
            source: card.details?.code ?? ""
            smooth: false
            fillMode: Image.PreserveAspectFit
            Accessible.name: Words.of("bankCard.code")
        }
    }
}
