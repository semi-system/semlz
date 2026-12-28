import QtQuick

// The number of an account that somebody has written, with a code for banking applications.
Question {
    id: dialog

    // As MessageModel.accountCard gives it.
    required property var details
    signal copyChosen(string number)

    objectName: "accountDialog"
    title: Words.of("content.bankAccount")
    message: Words.of("bankCard.check")

    BankCard {
        anchors.horizontalCenter: parent.horizontalCenter
        details: dialog.details
        room: parent.width
        onCopyChosen: number => dialog.copyChosen(number)
    }
    buttons: ActionButton {
        objectName: "closeAccount"
        kind: "main"
        text: Words.of("app.close")
        onClicked: dialog.close()
    }
}
