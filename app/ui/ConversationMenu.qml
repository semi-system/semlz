import QtQuick

// What can be done with one conversation.
PopupMenu {
    id: menu

    required property ConversationModel conversations
    // Taken from the row when the menu opens, so that it stays the same while it is open.
    required property var conversation
    property string page
    signal clearChosen()
    signal labelsChosen()
    // There are no digits yet that would show it again.
    signal pinNeeded()

    readonly property string key: conversation.key
    readonly property var main: [
        { name: "pin", icon: "pin", text: conversation.pinned ? Words.of("chats.unpin") : Words.of("chats.pin"), run: () => conversations.setPinned(key, !conversation.pinned) },
        conversation.muted
            ? { name: "unmute", icon: "bell", text: Words.of("chats.unmute"), run: () => conversations.mute(key, ConversationModel.NotAtAll) }
            : { name: "mute", icon: "bellOff", text: Words.of("chats.mute"), stays: true, run: () => menu.page = "mute" },
        conversation.unread
            ? { name: "read", icon: "tick", text: Words.of("chats.markRead"), run: () => conversations.setUnread(key, false) }
            : { name: "unread", icon: "chat", text: Words.of("chats.markUnread"), run: () => conversations.setUnread(key, true) },
        { name: "label", icon: "tag", text: Words.of("chats.label"), stays: true, run: () => menu.page = "label" },
        { name: "lifetime", icon: "clock", text: Words.of("chats.lifetime"), stays: true, run: () => menu.page = "lifetime" },
        conversation.aside
            ? { name: "first", icon: "chat", text: Words.of("chats.toFirst"), run: () => conversations.setAside(key, false) }
            : { name: "aside", icon: "down", text: Words.of("chats.toAside"), shown: conversations.twoBoxes, run: () => conversations.setAside(key, true) },
        conversation.hidden
            ? { name: "unhide", icon: "lock", text: Words.of("chats.unhide"), run: () => conversations.setHidden(key, false) }
            : { name: "hide", icon: "lock", text: Words.of("chats.hide"), run: () => conversations.hasHiddenPin() ? conversations.setHidden(key, true) : menu.pinNeeded() },
        { name: "clear", icon: "trash", text: Words.of("chats.clear"), danger: true, run: () => menu.clearChosen() }
    ].filter(action => action.shown !== false)
    readonly property var silence: [
        ["hour", Words.of("chats.muteFor.hour"), ConversationModel.Hour], ["fourHours", Words.of("chats.muteFor.fourHours"), ConversationModel.FourHours],
        ["morning", Words.of("chats.muteFor.morning"), ConversationModel.UntilMorning], ["always", Words.of("chats.muteFor.always"), ConversationModel.Always]
    ].map(choice => ({ name: "mute " + choice[0], icon: "clock", text: choice[1], run: () => conversations.mute(key, choice[2]) }))
    readonly property var lifetimes: [0, 1, 7, 14].map(days => ({
        name: "lifetime " + days, icon: "clock", ticked: days === conversation.lifetime,
        text: days === 0 ? Words.of("chats.lifetime.none") : Words.of("chats.lifetime.days", { count: days }),
        run: () => conversations.setLifetime(key, days)
    }))
    readonly property var labels: conversations.labels.map(label => ({
        name: "label " + label.id, icon: "tag", ink: label.color, text: label.name, ticked: label.id === conversation.label,
        // Choosing the one it has takes it away.
        run: () => conversations.setLabel(key, label.id === conversation.label ? 0 : label.id)
    })).concat([{ name: "edit labels", icon: "sliders", text: Words.of("labels.edit"), run: () => menu.labelsChosen() }])

    objectName: "conversationMenu"
    actions: page === "mute" ? silence : page === "lifetime" ? lifetimes : page === "label" ? labels : main
}
