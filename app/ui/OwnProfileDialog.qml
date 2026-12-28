import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs

// What others see of us.
Question {
    id: dialog

    required property MessageModel messages
    readonly property bool ready: profile.known && !profile.busy && name.text.trim() !== "" && profile.isBirthday(birthday.text)
    property string problem
    signal troubled(string key)
    signal pictureChosen(string source, string otherwise)

    function submit() {
        if (!ready)
            return;
        problem = "";
        profile.save(name.text, birthday.text, gender.value, about.text);
    }

    objectName: "ownProfile"
    title: Words.of("own.title")

    OwnProfile {
        id: profile
        messages: dialog.messages
        // Only the first time, or what is being typed would be gone.
        property bool filled
        onChanged: {
            if (filled)
                return;
            filled = true;
            name.text = profile.name;
            birthday.text = profile.birthday;
            gender.value = profile.gender;
            about.text = profile.about;
        }
        onSaved: dialog.close()
        onFailed: dialog.problem = Words.of("own.failed")
        onWordsDropped: dialog.problem = Words.of("own.wordsDropped")
        onBadPicture: dialog.problem = Words.of("group.trouble.picture")
        onLoadingFailed: {
            dialog.troubled("own.notLoaded");
            dialog.close();
        }
    }

    component Entry: Column {
        property alias label: label.text
        width: parent?.width ?? 0
        spacing: 5
        Text {
            id: label
            color: Theme.dim
            font.pixelSize: 13
        }
    }

    Column {
        width: parent.width
        spacing: 12

        Item {
            width: parent.width
            height: 76

            Avatar {
                id: face
                width: 76
                height: 76
                name: profile.name
                source: profile.avatar
                objectName: "ownFace"
                HoverHandler { enabled: profile.largeAvatar !== ""; cursorShape: Qt.PointingHandCursor }
                // Here and below, only for itself. Otherwise what lies under the popup is clicked as well.
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; enabled: profile.largeAvatar !== ""; onTapped: dialog.pictureChosen(profile.largeAvatar, profile.avatar) }
            }
            ActionButton {
                objectName: "ownPicture"
                anchors { left: face.right; leftMargin: 16; bottom: parent.verticalCenter; bottomMargin: -14 }
                text: Words.of("own.picture")
                enabled: profile.known && !profile.busy
                onClicked: chooser.active = true
            }
            Text {
                anchors { left: face.right; leftMargin: 16; bottom: parent.bottom }
                text: profile.phone
                textFormat: Text.PlainText
                color: Theme.dim
                font.pixelSize: 13
            }
        }
        Entry {
            id: earlier
            // The present one stands above.
            readonly property var pictures: profile.pictures.slice(1)
            property string chosen
            readonly property bool any: pictures.some(picture => picture.id === chosen)
            visible: pictures.length > 0
            label: Words.of("own.earlier")

            ListView {
                objectName: "earlierPictures"
                width: parent.width
                height: 56
                orientation: ListView.Horizontal
                boundsBehavior: Flickable.StopAtBounds
                spacing: 8
                clip: true
                model: earlier.pictures
                delegate: Rectangle {
                    id: one
                    required property var modelData
                    readonly property bool isChosen: modelData.id === earlier.chosen
                    objectName: "earlier " + modelData.id
                    width: 56
                    height: 56
                    radius: 28
                    color: "transparent"
                    border { width: isChosen ? 2 : 0; color: Theme.accent }
                    Accessible.role: Accessible.Button
                    Accessible.name: Words.of("own.earlier")
                    Avatar {
                        anchors.centerIn: parent
                        width: 48
                        height: 48
                        name: profile.name
                        source: one.modelData.source
                    }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    TapHandler {
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: earlier.chosen = one.isChosen ? "" : one.modelData.id
                    }
                }
            }
            Row {
                visible: earlier.any
                spacing: 8
                ActionButton {
                    objectName: "useEarlier"
                    implicitHeight: 34
                    text: Words.of("own.useAgain")
                    enabled: !profile.busy
                    onClicked: {
                        dialog.problem = "";
                        profile.usePicture(earlier.chosen);
                    }
                }
                SureButton {
                    objectName: "forgetEarlier"
                    text: Words.of("own.forgetPicture")
                    enabled: !profile.busy
                    onConfirmed: {
                        dialog.problem = "";
                        profile.forgetPicture(earlier.chosen);
                    }
                }
            }
        }
        Entry {
            label: Words.of("person.ownName")
            TextInputField {
                id: name
                objectName: "ownName"
                width: parent.width
                enabled: profile.known
                maximumLength: 40
                Accessible.name: Words.of("person.ownName")
                onAccepted: dialog.submit()
            }
        }
        Entry {
            label: Words.of("person.status")
            TextInputField {
                id: about
                objectName: "ownWords"
                width: parent.width
                enabled: profile.known
                maximumLength: 100
                Accessible.name: Words.of("person.status")
                onAccepted: dialog.submit()
            }
        }
        Row {
            width: parent.width
            spacing: 16

            Entry {
                width: 160
                label: Words.of("person.birthday")
                TextInputField {
                    id: birthday
                    objectName: "ownBirthday"
                    width: parent.width
                    enabled: profile.known
                    maximumLength: 10
                    placeholderText: Words.of("own.birthday.form")
                    wrong: text !== "" && !activeFocus && !profile.isBirthday(text)
                    Accessible.name: Words.of("person.birthday")
                    onAccepted: dialog.submit()
                }
            }
            Entry {
                width: 160
                label: Words.of("person.gender")
                Segmented {
                    id: gender
                    height: 46
                    enabled: profile.known
                    value: OwnProfile.Unknown
                    options: [{ value: OwnProfile.Male, text: Words.of("person.male") }, { value: OwnProfile.Female, text: Words.of("person.female") }]
                    onChosen: choice => value = choice
                }
            }
        }
        Text {
            objectName: "ownProblem"
            width: parent.width
            visible: text !== ""
            text: dialog.problem
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Theme.error
            font.pixelSize: 13
        }
        Loader {
            id: chooser
            active: false
            sourceComponent: FileDialog {
                title: Words.of("own.picture")
                nameFilters: [Words.of("files.pictures") + " (*.jpg *.jpeg *.png)"]
                onAccepted: {
                    dialog.problem = "";
                    profile.setPicture(selectedFile);
                    chooser.active = false;
                }
                onRejected: chooser.active = false
            }
            onLoaded: item.open()
        }
    }
    buttons: [
        ActionButton {
            text: Words.of("app.cancel")
            onClicked: dialog.close()
        },
        ActionButton {
            objectName: "saveOwn"
            kind: "main"
            text: Words.of("lock.save")
            enabled: dialog.ready
            onClicked: dialog.submit()
        }
    ]
}
