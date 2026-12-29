#include "Formatter.h"

#include <QTextDocument>

using namespace Qt::StringLiterals;

Formatter::Formatter(QObject *parent) : QSyntaxHighlighter(parent) { }

Formatter::~Formatter()
{
    // The base class changes the document once more, when this part is gone already.
    if (document())
        disconnect(document(), nullptr, this, nullptr);
}

void Formatter::setOf(QQuickTextDocument *of)
{
    if (of == m_of)
        return;
    if (document())
        disconnect(document(), nullptr, this, nullptr);
    m_of = of;
    QTextDocument *text = of ? of->textDocument() : nullptr;
    if (text) {
        // Before the base class hears of it and asks for the looks.
        connect(text, &QTextDocument::contentsChange, this, &Formatter::edited);
        m_text = text->toRawText();
        m_looks = QList<Look>(m_text.size());
    }
    setDocument(text);
    emit ofChanged();
}

void Formatter::edited()
{
    // What Qt reports may be more than what changed: input methods replace whole paragraphs by
    // themselves. So the texts are compared.
    const QString text = document()->toRawText();
    const qsizetype shorter = std::min(text.size(), m_text.size());
    qsizetype same = 0;
    while (same < shorter && text[same] == m_text[same])
        ++same;
    qsizetype sameEnd = 0;
    while (sameEnd < shorter - same && text[text.size() - 1 - sameEnd] == m_text[m_text.size() - 1 - sameEnd])
        ++sameEnd;
    const qsizetype gone = m_text.size() - same - sameEnd;
    const qsizetype came = text.size() - same - sameEnd;
    m_text = text;
    if (gone == 0 && came == 0)
        return;
    // Letters look like the one before them, and those that are written over like the first of these.
    const Look look = m_hasNext ? m_next : gone > 0 ? m_looks[same] : same > 0 ? m_looks[same - 1] : Look();
    m_looks.remove(same, gone);
    m_looks.insert(same, came, look);
    if (came > 0)
        m_hasNext = false;
}

void Formatter::setFrom(int from)
{
    if (from == m_from)
        return;
    m_from = from;
    m_hasNext = false;
    emit changed();
}

void Formatter::setTo(int to)
{
    if (to == m_to)
        return;
    m_to = to;
    emit changed();
}

void Formatter::setPeople(const QVariantList &people)
{
    if (people == m_people)
        return;
    m_people = people;
    rehighlight();
    emit changed();
}

void Formatter::setNameColor(const QColor &color)
{
    if (color == m_nameColor)
        return;
    m_nameColor = color;
    rehighlight();
    emit changed();
}

Look Formatter::current() const
{
    if (m_hasNext)
        return m_next;
    const qsizetype at = m_from < m_to ? m_from : m_from - 1;
    return m_looks.value(at);
}

template<typename Change>
void Formatter::apply(Change change)
{
    if (m_from == m_to) {
        m_next = current();
        change(m_next);
        m_hasNext = true;
    } else {
        for (qsizetype at = m_from; at < std::min<qsizetype>(m_to, m_looks.size()); ++at)
            change(m_looks[at]);
        rehighlight();
    }
    emit changed();
}

void Formatter::toggle(What what)
{
    const bool on = !(current().flags & what);
    apply([&](Look &look) { look.flags = quint8(on ? look.flags | what : look.flags & ~what); });
}

void Formatter::setColor(const QString &color)
{
    const quint8 wanted = quint8(colors().indexOf(color) + 1);
    const quint8 next = wanted == current().color ? 0 : wanted;
    apply([&](Look &look) { look.color = next; });
}

void Formatter::setSize(int size)
{
    const qint8 next = size == current().size ? 0 : qint8(size);
    apply([&](Look &look) { look.size = next; });
}

QString Formatter::color() const
{
    const quint8 color = current().color;
    return color ? colors().value(color - 1) : QString();
}

QStringList Formatter::colors()
{
    QStringList colors;
    for (const QString &color : Look::colors())
        colors.append(u'#' + color);
    return colors;
}

QVariantList Formatter::styles() const
{
    QVariantList list;
    for (const Style &style : stylesOf(m_looks))
        list.append(QVariantMap{{u"start"_s, style.start}, {u"length"_s, style.length}, {u"look"_s, style.look}});
    return list;
}

void Formatter::reset()
{
    m_looks.fill({});
    m_hasNext = false;
    rehighlight();
    emit changed();
}

void Formatter::highlightBlock(const QString &text)
{
    const qsizetype first = currentBlock().position();
    for (qsizetype start = 0, end = 0; start < text.size(); start = end) {
        const Look look = m_looks.value(first + start);
        for (end = start + 1; end < text.size() && m_looks.value(first + end) == look; ++end) { }
        if (look.isPlain())
            continue;
        QTextCharFormat format;
        if (look.flags & Look::Bold)
            format.setFontWeight(QFont::Bold);
        format.setFontItalic(look.flags & Look::Italic);
        format.setFontUnderline(look.flags & Look::Underline);
        format.setFontStrikeOut(look.flags & Look::Strike);
        if (look.color)
            format.setForeground(QColor(u'#' + Look::colors().value(look.color - 1)));
        if (look.size)
            format.setProperty(QTextFormat::FontPixelSize, m_pixelSize + (look.size < 0 ? -2 : look.size * 4));
        setFormat(int(start), int(end - start), format);
    }
    for (const Mention &name : mentionsIn(m_text, m_people)) {
        const qsizetype from = std::max<qsizetype>(0, name.start - first);
        const qsizetype to = std::min<qsizetype>(text.size(), name.start + name.length - first);
        for (qsizetype at = from; at < to; ++at) {
            QTextCharFormat look = format(int(at));
            look.setFontWeight(QFont::Bold);
            look.setFontUnderline(true);
            look.setForeground(m_nameColor);
            setFormat(int(at), 1, look);
        }
    }
}
