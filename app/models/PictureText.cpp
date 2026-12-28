#include "PictureText.h"

#include "PictureProvider.h"

#include <QClipboard>
#include <QGuiApplication>

#include <algorithm>
#include <limits>

using namespace Qt::StringLiterals;

PictureText::~PictureText()
{
    CoreClient *core = m_messages ? m_messages->core() : nullptr;
    if (!core)
        return;
    if (m_request)
        core->cancel(m_request);
    if (!m_reader)
        core->closeEyes();
}

void PictureText::setMessages(MessageModel *messages)
{
    if (messages == m_messages || !messages || !messages->core())
        return;
    m_messages = messages;
    emit messagesChanged();
    CoreClient *core = messages->core();
    connect(core, &CoreClient::commandDone, this, [this, core](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        m_request = 0;
        // Pictures without words, or that cannot be read, look the same: nothing is offered.
        m_known.insert(m_source, errorCode ? QList<PictureWord>() : core->takeWords(request));
        emit wordsChanged();
    });
    const QString source = std::exchange(m_source, {});
    setSource(source);
}

void PictureText::setSource(const QString &source)
{
    if (source == m_source)
        return;
    clear();
    m_source = source;
    if (m_request && m_messages)
        m_messages->core()->cancel(std::exchange(m_request, 0));
    emit sourceChanged();
    emit wordsChanged();
    if (m_automatic)
        read();
}

void PictureText::setAutomatic(bool automatic)
{
    if (automatic == m_automatic)
        return;
    m_automatic = automatic;
    emit automaticChanged();
    if (automatic)
        read();
}

void PictureText::setReader(PdfReader *reader)
{
    if (reader == m_reader)
        return;
    m_reader = reader;
    emit readerChanged();
    if (!reader)
        return;
    connect(&reader->pages(), &PdfPages::read, this, [this](int page, const QList<PictureWord> &words) {
        const QString source = u"page "_s + QString::number(page);
        if (source != m_source || m_known.contains(source))
            return;
        m_known.insert(source, words);
        emit wordsChanged();
    });
    if (m_automatic)
        read();
}

void PictureText::read()
{
    if (m_reader) {
        if (m_source.startsWith(u"page ") && !isRead())
            m_reader->pages().readWords(m_source.sliced(5).toInt());
        return;
    }
    const auto [account, address] = PictureProvider::parts(m_source);
    if (!m_messages || m_request || address.isEmpty() || isRead())
        return;
    m_request = m_messages->core()->loadWords(account, address);
    emit wordsChanged();
}

qsizetype PictureText::at(const QPointF &place) const
{
    const QList<PictureWord> all = words();
    const auto found = std::ranges::find_if(all, [&](const PictureWord &word) {
        // The letters themselves are small to hit.
        const qreal more = word.place.height() * 0.25;
        return word.place.adjusted(-more, -more, more, more).contains(place);
    });
    return found == all.end() ? -1 : found - all.begin();
}

qsizetype PictureText::nearest(const QPointF &place) const
{
    const QList<PictureWord> all = words();
    qsizetype best = -1;
    qreal least = std::numeric_limits<qreal>::max();
    for (qsizetype n = 0; n < all.size(); ++n) {
        const QRectF &word = all[n].place;
        const qreal x = std::max({word.left() - place.x(), 0.0, place.x() - word.right()});
        const qreal y = std::max({word.top() - place.y(), 0.0, place.y() - word.bottom()});
        // Beside a line is still in that line.
        const qreal far = x * x + 16 * y * y;
        if (far < least) {
            least = far;
            best = n;
        }
    }
    return best;
}

void PictureText::pick(qsizetype from, qsizetype to)
{
    if (from == m_from && to == m_to)
        return;
    m_from = from;
    m_to = to;
    emit pickedChanged();
}

bool PictureText::isPicked(const QPointF &place) const
{
    const qsizetype word = at(place);
    return word >= 0 && word >= std::min(m_from, m_to) && word <= std::max(m_from, m_to);
}

void PictureText::begin(const QPointF &place)
{
    const qsizetype word = nearest(place);
    pick(word, word);
}

void PictureText::extend(const QPointF &place)
{
    if (m_from >= 0)
        pick(m_from, nearest(place));
}

void PictureText::pickWord(const QPointF &place)
{
    const qsizetype word = at(place);
    if (word >= 0)
        pick(word, word);
}

void PictureText::pickAll()
{
    if (hasWords())
        pick(0, words().size() - 1);
}

void PictureText::clear()
{
    pick(-1, -1);
}

QVariantList PictureText::picked() const
{
    QVariantList lines;
    if (m_from < 0)
        return lines;
    const QList<PictureWord> all = words();
    QRectF line;
    const qsizetype last = std::min(std::max(m_from, m_to), all.size() - 1);
    for (qsizetype n = std::min(m_from, m_to); n <= last; ++n) {
        line = line.isNull() ? all[n].place : line.united(all[n].place);
        if (n == last || all[n + 1].line != all[n].line) {
            lines.append(line);
            line = {};
        }
    }
    return lines;
}

QString PictureText::text() const
{
    QString text;
    if (m_from < 0)
        return text;
    const QList<PictureWord> all = words();
    const qsizetype first = std::min(m_from, m_to);
    const qsizetype last = std::min(std::max(m_from, m_to), all.size() - 1);
    for (qsizetype n = first; n <= last; ++n) {
        if (n > first)
            text += all[n].line == all[n - 1].line ? u' ' : u'\n';
        text += all[n].text;
    }
    return text;
}

void PictureText::copy() const
{
    if (const QString marked = text(); !marked.isEmpty())
        QGuiApplication::clipboard()->setText(marked);
}
