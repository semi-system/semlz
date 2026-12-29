#include "ContentText.h"

#include "Faces.h"
#include "Language.h"

#include <QFileInfo>
#include <QHash>
#include <QLocale>

#include <algorithm>

using namespace Qt::StringLiterals;

bool isOwnNotes(const QString &name)
{
    return name == u"\u0001notes";
}

QString nameText(const QString &name)
{
    return isOwnNotes(name) ? words(u"person.ownNotes"_s) : name;
}

// What happened to a group: see crates/im-chat/src/group_news.rs.
static QString groupNews(const QString &body)
{
    const QStringList parts = body.split(u'\t');
    const QString you = u"\u0001you"_s;
    const QString act = parts.value(1);
    const bool begins = act == u"join_self" || act == u"update" || act == u"update_avatar"; // with who did it
    const QString who = parts.value(2);
    QStringList people = parts.value(3).split(u'\u0002', Qt::SkipEmptyParts);
    people.replaceInStrings(you, words(u"groupNews.You"_s));
    if (const int others = parts.value(4).toInt(); others > 0)
        people.append(words(u"groupNews.others"_s, {{u"count"_s, others}}));
    return words(u"groupNews."_s + act, {{u"who"_s, who.isEmpty() ? words(u"groupNews.somebody"_s) : who == you ? words(begins ? u"groupNews.You"_s : u"groupNews.you"_s) : who},
                                     {u"people"_s, people.isEmpty() ? words(u"groupNews.somebody"_s) : people.join(u", "_s)},
                                     {u"name"_s, parts.value(5)}});
}

QString contentText(MessageKind kind, const QString &body)
{
    const auto with = [&](const QString &bare, const QString &full, const QString &name) {
        return body.isEmpty() ? words(bare) : words(full, {{name, body}});
    };
    switch (kind) {
    case MessageKind::File:
        return words(u"content.file"_s, {{u"name"_s, body}});
    case MessageKind::Photo:
        return with(u"content.picture"_s, u"content.pictureWith"_s, u"text"_s);
    case MessageKind::Video:
        return with(u"content.video"_s, u"content.videoWith"_s, u"text"_s);
    case MessageKind::Sticker:
        return words(u"content.sticker"_s);
    case MessageKind::Voice:
        return words(u"content.voice"_s);
    case MessageKind::Gif:
        return words(u"content.gif"_s);
    case MessageKind::Contact:
        return with(u"content.contact"_s, u"content.contactOf"_s, u"name"_s);
    case MessageKind::Location:
        return with(u"content.location"_s, u"content.locationAt"_s, u"name"_s);
    case MessageKind::Reminder:
        return words(u"content.reminder"_s, {{u"title"_s, body}});
    case MessageKind::BankCard:
        return words(u"content.bankAccount"_s);
    case MessageKind::Poll:
        return words(u"content.poll"_s, {{u"question"_s, body}});
    case MessageKind::Call:
        return callTitle(body);
    case MessageKind::Unsupported:
        return words(body == u"end-to-end" ? u"content.endToEnd"_s : body == u"vanished" ? u"content.vanished"_s : u"content.unsupported"_s);
    case MessageKind::Text:
        return withFaces(body);
    case MessageKind::Notice:
        return body.startsWith(u"\u0001group\t") ? groupNews(body) : body;
    case MessageKind::Link:
    case MessageKind::Drawn:
        break;
    }
    return body;
}

QString callTitle(const QString &call)
{
    const bool video = call.contains(u" video "_s);
    if (call.endsWith(u" missed"_s))
        return words(video ? u"content.call.missedVideo"_s : u"content.call.missed"_s);
    return words(video ? u"content.call.video"_s : u"content.call.audio"_s);
}

QString callDetail(const QString &call, quint32 ms)
{
    const bool ours = call.startsWith(u"out "_s);
    const QString end = call.section(u' ', 2);
    if (end == u"took")
        return words(ours ? u"content.call.out"_s : u"content.call.in"_s) + (ms ? u" · "_s + durationText(ms) : QString());
    if (end == u"declined")
        return words(ours ? u"content.call.declined"_s : u"content.call.declinedHere"_s);
    if (end == u"busy")
        return words(u"content.call.busy"_s);
    if (end == u"cancelled")
        return words(u"content.call.cancelled"_s);
    return end == u"unanswered" ? words(u"content.call.unanswered"_s) : QString();
}

QString fileDetail(const QString &name, quint64 size)
{
    QStringList parts;
    if (const QString ending = QFileInfo(name).suffix(); !ending.isEmpty() && ending.size() <= 8)
        parts.append(ending.toUpper());
    if (size > 0)
        parts.append(sizeText(size));
    return parts.join(u" · "_s);
}

QString sizeText(quint64 bytes)
{
    const QLocale &locale = Language::instance().locale();
    if (bytes < 1024)
        return locale.toString(bytes) + u" B"_s;
    double value = double(bytes) / 1024;
    QString unit = u"KB"_s;
    for (const QString &next : {u"MB"_s, u"GB"_s}) {
        if (value < 1000)
            break;
        value /= 1024;
        unit = next;
    }
    // One decimal only where it says something.
    const bool exact = unit != u"KB"_s && value < 100;
    QString number = locale.toString(value, 'f', exact ? 1 : 0);
    if (exact && number.endsWith(locale.decimalPoint() + locale.zeroDigit()))
        number.chop(2);
    return number + u' ' + unit;
}

QString durationText(quint32 ms)
{
    const quint32 seconds = (ms + 500) / 1000;
    const QString tail = u"%1:%2"_s.arg(seconds / 60 % 60, seconds >= 3600 ? 2 : 1, 10, u'0')
                             .arg(seconds % 60, 2, 10, u'0');
    return seconds >= 3600 ? QString::number(seconds / 3600) + u':' + tail : tail;
}

QString reactionEmoji(const QString &icon)
{
    const QString face = faceOf(icon);
    // Some come as what they are.
    const bool isPicture = std::ranges::any_of(icon, [](QChar sign) { return sign.unicode() >= 0x2190; });
    return !face.isEmpty() ? face : isPicture ? icon : u"🙂"_s;
}
