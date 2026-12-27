#include "ContentText.h"

#include <QFileInfo>
#include <QHash>
#include <QLocale>

using namespace Qt::StringLiterals;

QString contentText(MessageKind kind, const QString &body)
{
    switch (kind) {
    case MessageKind::File:
        return u"Tệp: "_s + body;
    case MessageKind::Photo:
        return body.isEmpty() ? u"Hình ảnh"_s : u"Hình ảnh: "_s + body;
    case MessageKind::Video:
        return body.isEmpty() ? u"Video"_s : u"Video: "_s + body;
    case MessageKind::Sticker:
        return u"Nhãn dán"_s;
    case MessageKind::Voice:
        return u"Tin thoại"_s;
    case MessageKind::Gif:
        return u"Ảnh động"_s;
    case MessageKind::Contact:
        return u"Danh thiếp: "_s + body;
    case MessageKind::Location:
        return body.isEmpty() ? u"Vị trí"_s : u"Vị trí: "_s + body;
    case MessageKind::Reminder:
        return u"Nhắc hẹn: "_s + body;
    case MessageKind::BankCard:
        return u"Tài khoản ngân hàng"_s;
    case MessageKind::Text:
    case MessageKind::Link:
    case MessageKind::Notice:
    case MessageKind::Unsupported:
        break;
    }
    return body;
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
    static const QLocale vietnamese(QLocale::Vietnamese, QLocale::Vietnam);
    if (bytes < 1024)
        return vietnamese.toString(bytes) + u" B"_s;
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
    QString number = vietnamese.toString(value, 'f', exact ? 1 : 0);
    if (exact && number.endsWith(u",0"_s))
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
