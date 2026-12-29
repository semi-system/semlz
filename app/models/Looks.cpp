#include "Looks.h"

#include "BankNumbers.h"
#include "FaceSheet.h"
#include "Faces.h"
#include "Preferences.h"

#include <QHash>
#include <QRegularExpression>
#include <QUrl>

using namespace Qt::StringLiterals;

const QStringList &Look::colors()
{
    static const QStringList colors{u"db342e"_s, u"f27806"_s, u"f7b503"_s, u"15a85f"_s};
    return colors;
}

QList<Look> looksOf(const QList<Style> &styles, qsizetype length)
{
    QList<Look> looks(length);
    for (const Style &style : styles) {
        if (style.start >= length)
            continue;
        const qsizetype end = std::min<qsizetype>(length, qsizetype(style.start) + style.length);
        for (const QString &one : style.look.split(u',', Qt::SkipEmptyParts)) {
            const auto change = [&](auto apply) {
                for (qsizetype at = style.start; at < end; ++at)
                    apply(looks[at]);
            };
            if (one == u"b" || one == u"i" || one == u"u" || one == u"s") {
                const quint8 flag = one == u"b"   ? Look::Bold
                                    : one == u"i" ? Look::Italic
                                    : one == u"u" ? Look::Underline
                                                  : Look::Strike;
                change([&](Look &look) { look.flags |= flag; });
            } else if (one.startsWith(u"c_")) {
                const quint8 color = quint8(Look::colors().indexOf(one.sliced(2).toLower()) + 1);
                change([&](Look &look) { look.color = color; });
            } else if (one.startsWith(u"f_")) {
                const int points = one.sliced(2).toInt();
                const qint8 size = points >= 20 ? 2 : points >= 16 ? 1 : points > 0 && points <= 13 ? -1 : 0;
                change([&](Look &look) { look.size = size; });
            }
        }
    }
    return looks;
}

QList<Style> stylesOf(const QList<Look> &looks)
{
    QList<Style> styles;
    for (qsizetype start = 0, end = 0; start < looks.size(); start = end) {
        const Look &look = looks[start];
        for (end = start + 1; end < looks.size() && looks[end] == look; ++end) { }
        if (look.isPlain())
            continue;
        QStringList parts;
        if (look.flags & Look::Bold)
            parts.append(u"b"_s);
        if (look.flags & Look::Italic)
            parts.append(u"i"_s);
        if (look.flags & Look::Underline)
            parts.append(u"u"_s);
        if (look.flags & Look::Strike)
            parts.append(u"s"_s);
        if (look.color)
            parts.append(u"c_"_s + Look::colors().value(look.color - 1));
        if (look.size)
            parts.append(look.size < 0 ? u"f_13"_s : look.size == 1 ? u"f_18"_s : u"f_20"_s);
        styles.append({.start = quint32(start), .length = quint32(end - start), .look = parts.join(u',')});
    }
    return styles;
}

// For lines that begin inside a list: what stands before them.
static QHash<qsizetype, QString> marksOf(const QString &text, const QList<Style> &styles)
{
    QHash<qsizetype, QString> marks;
    int number = 0;
    for (qsizetype line = 0; line <= text.size();) {
        const Style *list = nullptr;
        for (const Style &style : styles) {
            if (style.look.contains(u"lst_") && style.start <= line && line < qsizetype(style.start) + style.length)
                list = &style;
        }
        const bool numbered = list && list->look.contains(u"lst_2");
        number = numbered ? number + 1 : 0;
        if (list)
            marks.insert(line, numbered ? QString::number(number) + u". "_s : u"• "_s);
        const qsizetype next = text.indexOf(u'\n', line);
        if (next < 0)
            break;
        line = next + 1;
    }
    return marks;
}

QList<WebLink> linksIn(const QString &text)
{
    // Most texts have none, and this is asked for every text on the screen.
    if (!text.contains(u'.') && !text.contains(u"://"))
        return {};
    // A name alone is known by its ending. Those that files have as well, such as .zip, are left out.
    static const QRegularExpression address(uR"((?<![\w@./])(?:https?://|www\.|zalo\.me/)[^\s<>"“”]+)"
                                            uR"(|(?<![\p{L}\p{M}\p{N}_@./\\-])(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+)"
                                            uR"((?:vn|com|net|org|edu|gov|info|biz|dev|app|io|xyz|online|shop|store|site|tech|cloud|asia|ai|be|co|gg|gl|ly|me|to|tv|cc)"
                                            uR"(|us|uk|eu|de|fr|nl|ru|jp|kr|cn|hk|tw|sg|th|id|my|ph|la|kh|in|au|ca|pro|live|news|blog|link|club|vip|top|fun|space|website|world)"
                                            uR"()(?![\p{L}\p{M}\p{N}_@-]|\.[\p{L}\p{N}])(?::\d{1,5})?(?:[/?#][^\s<>"“”]*)?)"_s,
                                            QRegularExpression::CaseInsensitiveOption);
    QList<WebLink> links;
    for (auto found = address.globalMatch(text); found.hasNext();) {
        const QRegularExpressionMatch match = found.next();
        QStringView page = match.capturedView();
        // What ends the sentence does not belong to the address, nor does a bracket opened before it.
        while (!page.isEmpty()
               && (QStringView(u".,;:!?'…").contains(page.back()) || (page.back() == u')' && page.count(u')') > page.count(u'('))
                   || (page.back() == u']' && page.count(u']') > page.count(u'['))))
            page.chop(1);
        const bool whole = page.startsWith(u"http://", Qt::CaseInsensitive) || page.startsWith(u"https://", Qt::CaseInsensitive);
        const QUrl url(whole ? page.toString() : u"https://"_s + page.toString(), QUrl::StrictMode);
        if (url.isValid() && url.host().contains(u'.'))
            links.append({match.capturedStart(), page.size(), url.toString(QUrl::FullyEncoded)});
    }
    return links;
}

// Numbers of phones in Vietnam, without what groups the digits.
static QList<WebLink> phonesIn(const QString &text)
{
    static const QRegularExpression phone(uR"((?<![\p{L}\p{N}_@./+-])(?:\+?84[ .-]?|0)((?:[35789]\d|2\d{2})(?:[ .-]?\d){7})(?![\p{L}\p{N}_@]|[ .-]?\d))"_s);
    QList<WebLink> phones;
    for (auto found = phone.globalMatch(text); found.hasNext();) {
        const QRegularExpressionMatch match = found.next();
        QString number = match.captured(1);
        number.removeIf([](QChar letter) { return !letter.isDigit(); });
        phones.append({match.capturedStart(), match.capturedLength(), u"phone:0"_s + number});
    }
    return phones;
}

// With those that are written as themselves, if there are pictures for them.
static QList<Face> allFacesIn(const QString &text)
{
    QList<Face> faces = facesIn(text);
    if (!FaceSheet::instance().ready())
        return faces;
    QList<Face> all;
    auto known = faces.cbegin();
    for (qsizetype at = 0; at < text.size();) {
        if (known != faces.cend() && known->start == at) {
            all.append(*known);
            at += known++->length;
        } else if (const qsizetype length = FaceSheet::lengthAt(text, at)) {
            all.append({at, length, text.sliced(at, length)});
            at += length;
        } else {
            ++at;
        }
    }
    return all;
}

// Whether a few faces are all there is. Then they are drawn larger.
static bool isOnlyFaces(const QString &text, const QList<Face> &faces)
{
    constexpr qsizetype Few = 3;
    if (faces.isEmpty() || faces.size() > Few)
        return false;
    qsizetype drawn = 0;
    for (const Face &face : faces)
        drawn += face.length;
    return drawn + std::ranges::count_if(text, [](QChar letter) { return letter.isSpace(); }) == text.size();
}

static QString imageOf(const QString &face, const Look &look, bool large)
{
    const QString source = FaceSheet::instance().sourceOf(face);
    if (source.isEmpty())
        return {};
    const int letters = look.size < 0 ? 13 : look.size == 1 ? 18 : look.size ? 20 : Preferences::instance().textSize();
    return u"<img src=\"%1\" width=\"%2\" height=\"%2\" align=\"middle\">"_s.arg(source).arg(qRound(letters * (large ? 2.5 : 1.4)));
}

QList<Mention> mentionsIn(const QString &text, const QVariantList &people)
{
    QList<Mention> mentions;
    for (const QVariant &entry : people) {
        const QVariantMap person = entry.toMap();
        const QString name = u'@' + person[u"name"_s].toString();
        const auto taken = [&](qsizetype start) {
            return std::ranges::any_of(mentions, [&](const Mention &known) {
                return start < known.start + known.length && known.start < start + name.size();
            });
        };
        qsizetype start = text.indexOf(name);
        while (start >= 0 && taken(start))
            start = text.indexOf(name, start + 1);
        if (start >= 0)
            mentions.append({.userId = person[u"id"_s].toString(), .start = quint32(start), .length = quint32(name.size())});
    }
    std::ranges::sort(mentions, {}, &Mention::start);
    return mentions;
}

QString styledText(const QString &text, const QList<Mention> &mentions, const QList<Style> &styles)
{
    QList<Look> looks = looksOf(styles, text.size());
    qsizetype named = 0;
    QList<WebLink> names;
    for (const Mention &mention : mentions) {
        const qsizetype end = qsizetype(mention.start) + mention.length;
        // They come sorted. Whatever overlaps or lies outside is not what was meant.
        if (qsizetype(mention.start) < named || end > text.size())
            continue;
        for (qsizetype at = mention.start; at < end; ++at)
            looks[at].flags |= Look::Bold;
        if (!mention.userId.isEmpty() && mention.length)
            names.append({mention.start, mention.length, u"person:"_s + mention.userId});
        named = end;
    }
    const QHash<qsizetype, QString> marks = marksOf(text, styles);
    // What lies inside of a name or an address is nothing of its own.
    const auto add = [&names](QList<WebLink> links) {
        links.removeIf([&](const WebLink &link) {
            return std::ranges::any_of(names, [&](const WebLink &name) { return link.start < name.start + name.length && name.start < link.start + link.length; });
        });
        names += links;
    };
    add(linksIn(text));
    QList<WebLink> accounts;
    for (const BankNumber &account : bankNumbersIn(text))
        accounts.append({account.start, account.length, u"bank:"_s + account.bin + u':' + account.number});
    add(accounts);
    add(phonesIn(text));
    QList<WebLink> &links = names;
    std::ranges::sort(links, {}, &WebLink::start);
    const QList<Face> faces = allFacesIn(text);
    const bool pictured = FaceSheet::instance().ready() && !faces.isEmpty();
    const bool large = isOnlyFaces(text, faces);
    if (links.isEmpty() && marks.isEmpty() && !pictured && std::ranges::all_of(looks, &Look::isPlain))
        return {};
    auto face = faces.begin();
    QString result;
    auto link = links.begin();
    for (qsizetype start = 0, end = 0; start < text.size(); start = end) {
        const Look look = looks[start];
        const bool linked = link != links.end() && start >= link->start;
        const qsizetype limit = link == links.end() ? text.size() : linked ? link->start + link->length : link->start;
        while (face != faces.end() && face->start < start)
            ++face;
        const bool isFace = face != faces.end() && face->start == start;
        const qsizetype before = isFace ? start + face->length : face != faces.end() ? face->start : text.size();
        for (end = start + 1; end < limit && end < before && (isFace || (looks[end] == look && !marks.contains(end))); ++end) { }
        result += marks.value(start);
        QString open, close;
        const auto tag = [&](const QString &name, const QString &more = {}) {
            open += u'<' + name + more + u'>';
            close.prepend(u"</"_s + name + u'>');
        };
        if (linked)
            tag(u"a"_s, u" href=\""_s + link->url.toHtmlEscaped() + u'"');
        if (look.flags & Look::Bold)
            tag(u"b"_s);
        if (look.flags & Look::Italic)
            tag(u"i"_s);
        if (look.flags & Look::Underline)
            tag(u"u"_s);
        if (look.flags & Look::Strike)
            tag(u"s"_s);
        if (look.color || look.size) {
            tag(u"font"_s, (look.color ? u" color=\"#"_s + Look::colors().value(look.color - 1) + u'"' : QString())
                               + (look.size ? u" size=\""_s + QString::number(look.size < 0 ? 2 : look.size + 3) + u'"' : QString()));
        }
        const bool whole = isFace && end == before;
        const QString words = whole ? face->picture : text.sliced(start, end - start);
        const QString image = whole ? imageOf(text.sliced(start, end - start), look, large) : QString();
        result += open + (image.isEmpty() ? words.toHtmlEscaped().replace(u'\n', u"<br>"_s) : image) + close;
        if (linked && end == limit)
            ++link;
    }
    return result;
}
