#include "Faces.h"

#include <QHash>

#include <algorithm>

using namespace Qt::StringLiterals;

// The nearest pictures there are to what the official clients draw. `:v` has none.
using Pictures = std::initializer_list<std::pair<QString, QString>>;
static const Pictures &inOrder()
{
    static const Pictures all{
        {u":)"_s, u"🙂"_s},          {u":~"_s, u"😟"_s},        {u":b"_s, u"😍"_s},          {u":')"_s, u"😂"_s},
        {u"8-)"_s, u"😎"_s},         {u":-(("_s, u"😭"_s},      {u":$"_s, u"☺️"_s},           {u":3"_s, u"😊"_s},
        {u":z"_s, u"😴"_s},          {u":(("_s, u"😢"_s},       {u"&-("_s, u"😰"_s},         {u":-h"_s, u"😡"_s},
        {u":p"_s, u"😜"_s},          {u":d"_s, u"😁"_s},        {u":o"_s, u"😮"_s},          {u":("_s, u"🙁"_s},
        {u";-)"_s, u"😏"_s},         {u"--b"_s, u"😥"_s},       {u":))"_s, u"😎"_s},         {u":-*"_s, u"😘"_s},
        {u";p"_s, u"🤭"_s},          {u";-d"_s, u"😌"_s},       {u"/-showlove"_s, u"🥰"_s},  {u";d"_s, u"🤔"_s},
        {u";o"_s, u"🙄"_s},          {u";g"_s, u"😋"_s},        {u"|-)"_s, u"😪"_s},         {u":!"_s, u"😨"_s},
        {u":l"_s, u"😠"_s},          {u":>"_s, u"😆"_s},        {u":;"_s, u"😎"_s},          {u";f"_s, u"😤"_s},
        {u":wipe"_s, u"😅"_s},       {u":-dig"_s, u"👃"_s},     {u":handclap"_s, u"👏"_s},   {u"b-)"_s, u"😄"_s},
        {u":-r"_s, u"😤"_s},         {u":-<"_s, u"😒"_s},       {u":-o"_s, u"🥱"_s},         {u";-s"_s, u"🤬"_s},
        {u";?"_s, u"😕"_s},          {u";-x"_s, u"🤫"_s},       {u":-f"_s, u"😵"_s},         {u"8*)"_s, u"🤩"_s},
        {u";!"_s, u"🌚"_s},          {u";-!"_s, u"💀"_s},       {u";xx"_s, u"🤕"_s},         {u":-bye"_s, u"👋"_s},
        {u">-|"_s, u"😤"_s},         {u"p-("_s, u"🥺"_s},       {u":--|"_s, u"😞"_s},        {u":q"_s, u"😫"_s},
        {u"x-)"_s, u"😏"_s},         {u":*"_s, u"😚"_s},        {u";-a"_s, u"😱"_s},         {u"8*"_s, u"🥺"_s},
        {u":|"_s, u"😑"_s},          {u":x"_s, u"🤐"_s},        {u":t"_s, u"🤮"_s},          {u";-/"_s, u"🤕"_s},
        {u":-l"_s, u"😒"_s},         {u"$-)"_s, u"🤑"_s},       {u":-|"_s, u"😳"_s},         {u":+"_s, u"🥷"_s},
        {u";8"_s, u"😫"_s},          {u"/-beer"_s, u"🍺"_s},    {u"/-coffee"_s, u"☕"_s},    {u"/-rose"_s, u"🌹"_s},
        {u"/-fade"_s, u"🥀"_s},      {u"/-bd"_s, u"🔪"_s},      {u"/-bome"_s, u"💣"_s},      {u"/-cake"_s, u"🎂"_s},
        {u"/-heart"_s, u"❤️"_s},      {u"/-break"_s, u"💔"_s},   {u"/-shit"_s, u"💩"_s},      {u"/-li"_s, u"⚡"_s},
        {u"/-flag"_s, u"🇻🇳"_s},      {u"/-strong"_s, u"👍"_s},  {u"/-weak"_s, u"👎"_s},      {u"/-ok"_s, u"👌"_s},
        {u"/-v"_s, u"✌️"_s},          {u"/-thanks"_s, u"🙏"_s},  {u"/-punch"_s, u"✊"_s},     {u"/-share"_s, u"🤝"_s},
        {u"_()_"_s, u"🙏"_s},        {u"/-no"_s, u"☝️"_s},       {u"/-bad"_s, u"🤙"_s},       {u"/-loveu"_s, u"🤟"_s},
    };
    return all;
}

static const QHash<QString, QString> &pictures()
{
    static const QHash<QString, QString> all(inOrder());
    return all;
}

QStringList faceCodes()
{
    QStringList codes;
    for (const auto &[code, picture] : inOrder()) {
        // The same face as `:q`.
        if (code != u";8")
            codes.append(code);
    }
    codes.append(u":v"_s);
    return codes;
}

static constexpr qsizetype Longest = 10; // /-showlove

QString faceOf(const QString &code)
{
    return pictures().value(code.toLower());
}

QList<Face> facesIn(const QString &text)
{
    QList<Face> faces;
    for (qsizetype start = 0, end = 0; start < text.size(); start = end + 1) {
        end = start;
        while (end < text.size() && !text[end].isSpace())
            ++end;
        // Most words are none, and this is asked for every text on the screen.
        const QStringView word = QStringView(text).sliced(start, end - start);
        if (word.size() < 2 || std::ranges::none_of(word, [](QChar sign) { return QStringView(u"-;*:_").contains(sign); }))
            continue;
        QList<Face> here;
        qsizetype at = 0;
        while (at < word.size()) {
            qsizetype length = std::min(Longest, word.size() - at);
            QString picture;
            for (; length > 1 && picture.isEmpty(); --length)
                picture = faceOf(word.sliced(at, length).toString());
            // Only the service itself has a picture for this one.
            if (picture.isEmpty() && word.sliced(at).startsWith(u":v", Qt::CaseInsensitive)) {
                picture = word.sliced(at, 2).toString();
                length = 1;
            }
            if (picture.isEmpty())
                break;
            here.append({start + at, length + 1, picture});
            at += length + 1;
        }
        if (at == word.size())
            faces += here;
    }
    return faces;
}

QString withFaces(const QString &text)
{
    QString result;
    qsizetype done = 0;
    for (const Face &face : facesIn(text)) {
        result += QStringView(text).sliced(done, face.start - done);
        result += face.picture;
        done = face.start + face.length;
    }
    return result.isEmpty() ? text : result + QStringView(text).sliced(done);
}
