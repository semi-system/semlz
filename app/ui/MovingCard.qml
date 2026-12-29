import QtQuick
import QtQuick.Controls.Basic

// Moves the history to another computer in the same network, or gets it from there.
Rectangle {
    id: card

    // Belongs to someone who stays when this card goes away.
    required property HistoryFile keeper
    property bool ready: true
    // Being signed in somewhere else is no obstacle for giving.
    property bool canOffer: true
    // Whether the code of the other computer is being typed.
    property bool asks
    readonly property bool idle: keeper.act === HistoryFile.Nothing
    readonly property bool offers: keeper.act === HistoryFile.Offering

    function fetch() {
        asks = false;
        keeper.fetch(code.text, address.text);
    }

    width: parent?.width ?? 0
    height: content.height + 32
    radius: 11
    color: Theme.sidebar
    border { width: 1; color: Theme.line }

    Column {
        id: content
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 }
        spacing: 12

        Text {
            width: parent.width
            text: Words.of("moving.title")
            wrapMode: Text.Wrap
            color: Theme.text
            font.pixelSize: 15
        }
        Text {
            readonly property var failures: ({
                [HistoryFile.NothingToGive]: "moving.nothing",
                [HistoryFile.NobodyCame]: "moving.nobodyCame",
                [HistoryFile.InTheWay]: "moving.inTheWay",
                [HistoryFile.NotMoved]: "moving.failed",
                [HistoryFile.WrongCode]: "moving.wrongCode",
                [HistoryFile.NotFound]: "moving.notFound",
                [HistoryFile.NotFetched]: "moving.failed",
                [HistoryFile.OtherAccount]: "moving.otherAccount",
                [HistoryFile.Unreadable]: "moving.unreadable"
            })
            readonly property bool failed: card.idle && !card.asks && failures[card.keeper.result] !== undefined

            objectName: "movingState"
            width: parent.width
            text: card.asks ? Words.of("moving.enterCode")
                  : card.keeper.code !== "" ? Words.of("moving.waiting")
                  : card.offers ? Words.of("moving.preparing")
                  : !card.idle ? Words.of("moving.fetching")
                  : failed ? Words.of(failures[card.keeper.result])
                  : card.keeper.result === HistoryFile.Moved ? Words.of("moving.moved", { count: card.keeper.count })
                  : card.keeper.result === HistoryFile.TakenIn ? Words.of("moving.fetched", { count: card.keeper.count })
                  : Words.of("moving.detail")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            lineHeight: 1.15
            color: failed ? Theme.error : Theme.dim
            font.pixelSize: 13
        }
        TextEdit {
            objectName: "movingCode"
            visible: card.keeper.code !== ""
            width: parent.width
            text: card.keeper.code
            readOnly: true
            selectByMouse: true
            color: Theme.text
            selectionColor: Theme.accent
            selectedTextColor: Theme.accentText
            font { pixelSize: 24; weight: Font.DemiBold; letterSpacing: 1 }
            Accessible.name: Words.of("moving.code")
        }
        Text {
            visible: card.keeper.code !== "" && card.keeper.address !== ""
            width: parent.width
            text: Words.of("moving.address", { address: card.keeper.address })
            wrapMode: Text.Wrap
            color: Theme.dim
            font.pixelSize: 13
        }
        TextInputField {
            id: code
            objectName: "enterMovingCode"
            visible: card.asks
            width: Math.min(parent.width, 340)
            placeholderText: Words.of("moving.code")
            maximumLength: 40
            onAccepted: card.fetch()
        }
        TextInputField {
            id: address
            objectName: "enterMovingAddress"
            visible: card.asks
            width: code.width
            placeholderText: Words.of("moving.enterAddress")
            maximumLength: 15
            onAccepted: card.fetch()
        }
        Rectangle {
            visible: !card.idle
            width: parent.width
            height: 6
            radius: 3
            color: Theme.field
            Rectangle {
                width: parent.width * card.keeper.progress
                height: parent.height
                radius: 3
                color: Theme.accent
                Behavior on width { NumberAnimation { duration: 200 } }
            }
        }
        Flow {
            width: parent.width
            spacing: 10
            ActionButton {
                objectName: "offerHistory"
                visible: card.idle && !card.asks
                implicitHeight: 36
                enabled: card.canOffer
                text: Words.of("moving.offer")
                onClicked: card.keeper.offer()
            }
            ActionButton {
                objectName: "askForHistory"
                visible: card.idle && !card.asks
                implicitHeight: 36
                enabled: card.ready
                text: Words.of("moving.ask")
                onClicked: {
                    code.clear();
                    card.asks = true;
                    code.forceActiveFocus();
                }
            }
            ActionButton {
                objectName: "fetchHistory"
                visible: card.asks
                implicitHeight: 36
                enabled: card.ready && code.text.trim() !== ""
                text: Words.of("moving.fetch")
                onClicked: card.fetch()
            }
            ActionButton {
                objectName: "stopMoving"
                visible: !card.idle || card.asks
                implicitHeight: 36
                text: Words.of("history.stop")
                onClicked: card.asks ? card.asks = false : card.keeper.stop()
            }
        }
    }
}
