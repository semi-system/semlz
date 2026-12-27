#pragma once

#include "CoreClient.h"

// The name of a conversation or a contact. Our own notes have one that the core leaves to us.
QString nameText(const QString &name);
bool isOwnNotes(const QString &name);
// What a message says in words: its own text, or what kind of thing it is.
QString contentText(MessageKind kind, const QString &body);
// "PDF · 860 KB", as far as either is known.
QString fileDetail(const QString &name, quint64 size);
// "12 B", "860 KB", "1,2 MB"
QString sizeText(quint64 bytes);
// "0:12", "1:05:00"
QString durationText(quint32 ms);
// The picture for one of the server's codes.
QString reactionEmoji(const QString &icon);
