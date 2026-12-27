import QtQuick

// What can be done with one conversation.
PopupMenu {
    id: menu

    required property ConversationModel conversations
    // Taken from the row when the menu opens, so that it stays the same while it is open.
    required property var conversation
    property string page

    readonly property string key: conversation.key
    readonly property var main: [
        { name: "pin", icon: "pin", text: conversation.pinned ? Words.of("chats.unpin") : Words.of("chats.pin"), run: () => conversations.setPinned(key, !conversation.pinned) },
        conversation.muted
            ? { name: "unmute", icon: "bell", text: Words.of("chats.unmute"), run: () => conversations.mute(key, ConversationModel.NotAtAll) }
            : { name: "mute", icon: "bellOff", text: Words.of("chats.mute"), stays: true, run: () => menu.page = "mute" }
    ].concat(conversations.labels.length > 0 ? [{ name: "label", icon: "tag", text: Words.of("chats.label"), stays: true, run: () => menu.page = "label" }] : [])
    readonly property var silence: [
        ["hour", Words.of("chats.muteFor.hour"), ConversationModel.Hour], ["fourHours", Words.of("chats.muteFor.fourHours"), ConversationModel.FourHours],
        ["morning", Words.of("chats.muteFor.morning"), ConversationModel.UntilMorning], ["always", Words.of("chats.muteFor.always"), ConversationModel.Always]
    ].map(choice => ({ name: "mute " + choice[0], icon: "clock", text: choice[1], run: () => conversations.mute(key, choice[2]) }))
    readonly property var labels: conversations.labels.map(label => ({
        name: "label " + label.id, icon: "tag", ink: label.color, text: label.name, ticked: label.id === conversation.label,
        // Choosing the one it has takes it away.
        run: () => conversations.setLabel(key, label.id === conversation.label ? 0 : label.id)
    }))

    objectName: "conversationMenu"
    actions: page === "mute" ? silence : page === "label" ? labels : main
}
