#include "ContentText.h"

#include "Language.h"

#include <QFileInfo>
#include <QHash>
#include <QLocale>

using namespace Qt::StringLiterals;

bool isOwnNotes(const QString &name)
{
    return name == u"\u0001notes";
}

QString nameText(const QString &name)
{
    return isOwnNotes(name) ? words(u"person.ownNotes"_s) : name;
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
        return words(body == u"end-to-end" ? u"content.endToEnd"_s : u"content.unsupported"_s);
    case MessageKind::Text:
    case MessageKind::Link:
    case MessageKind::Notice:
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
    static const QHash<QString, QString> pictures{
        {u"/-heart"_s, u"❤️"_s}, {u"/-strong"_s, u"👍"_s}, {u":>"_s, u"😆"_s},     {u":o"_s, u"😮"_s},
        {u":-(("_s, u"😭"_s},    {u":-h"_s, u"😡"_s},      {u"/-weak"_s, u"👎"_s}, {u":')"_s, u"😂"_s},
        {u":-*"_s, u"😘"_s},     {u";xx"_s, u"🥰"_s},      {u"/-rose"_s, u"🌹"_s}, {u"/-beer"_s, u"🍻"_s},
        {u"/-ok"_s, u"👌"_s},    {u"/-thanks"_s, u"🙏"_s}, {u"_()_"_s, u"🙏"_s},   {u":handclap"_s, u"👏"_s},
        {u"/-v"_s, u"✌️"_s},      {u"/-bd"_s, u"🎂"_s},     {u"/-coffee"_s, u"☕"_s}, {u"/-punch"_s, u"👊"_s},
        {u"/-share"_s, u"🤝"_s}, {u"/-fade"_s, u"🥀"_s},   {u"/-bome"_s, u"💣"_s}, {u"/-shit"_s, u"💩"_s},
        {u"/-break"_s, u"💔"_s}, {u"/-no"_s, u"🙅"_s},     {u"/-bad"_s, u"👎"_s},  {u"/-loveu"_s, u"🤟"_s},
        {u";-d"_s, u"😁"_s},     {u";-)"_s, u"😉"_s},      {u";-/"_s, u"😜"_s},    {u"b-)"_s, u"😎"_s},
        {u";-s"_s, u"😕"_s},     {u":))"_s, u"🤣"_s},      {u"$-)"_s, u"🤑"_s},
    };
    return pictures.value(icon, u"🙂"_s);
}
