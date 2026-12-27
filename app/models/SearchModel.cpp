#include "SearchModel.h"

#include "ContentText.h"
#include "Language.h"
#include "Names.h"
#include "TimeText.h"

using namespace Qt::StringLiterals;

SearchModel::SearchModel(QObject *parent) : QObject(parent)
{
    m_later.setSingleShot(true);
    m_later.setInterval(180);
    connect(&m_later, &QTimer::timeout, this, &SearchModel::look);
    connect(&Language::instance(), &Language::changed, this, &SearchModel::look);
}

SearchModel::~SearchModel()
{
    if (m_conversations && m_conversations->core())
        m_conversations->core()->cancel(m_request);
}

void SearchModel::setWords(const QString &words)
{
    if (words == m_words)
        return;
    m_words = words;
    emit wordsChanged();
    m_later.start();
    emit hitsChanged();
}

void SearchModel::setWithin(const QString &key)
{
    if (key == m_within)
        return;
    m_within = key;
    emit withinChanged();
    look();
}

void SearchModel::look()
{
    CoreClient *core = m_conversations ? m_conversations->core() : nullptr;
    if (core) {
        core->cancel(m_request);
        if (!m_answers)
            m_answers = connect(core, &CoreClient::commandDone, this, [this](quint64 request) { show(request); });
    }
    m_request = 0;
    // One letter is in nearly every message.
    if (!core || m_words.trimmed().size() < 2)
        m_hits.clear();
    else
        m_request = core->search(m_conversations->account(), m_words, m_within);
    emit hitsChanged();
}

void SearchModel::show(quint64 request)
{
    if (request != m_request)
        return;
    m_request = 0;
    m_hits.clear();
    const QDateTime now = QDateTime::currentDateTime();
    for (const HitRow &hit : m_conversations->core()->takeHits(request)) {
        const QString text = marked(contentText(hit.kind, hit.body).simplified(), m_words);
        const QString line = hit.outgoing ? ::words(u"content.mine"_s, {{u"text"_s, text}})
                             : hit.conversationKey.startsWith(u"g:") && !hit.senderName.isEmpty()
                                 ? hit.senderName.toHtmlEscaped() + u": "_s + text
                                 : text;
        m_hits.append(QVariantMap{{u"key"_s, hit.conversationKey},
                                  {u"localId"_s, hit.localId},
                                  {u"title"_s, m_conversations->titleOf(hit.conversationKey)},
                                  {u"avatar"_s, m_conversations->avatarOf(hit.conversationKey)},
                                  {u"text"_s, line},
                                  {u"time"_s, listTime(hit.timestamp, now)}});
    }
    emit hitsChanged();
}

QString SearchModel::marked(const QString &text, const QString &words)
{
    // Letter by letter, so that places in the plain text are places in the original.
    QString plain;
    for (const QChar letter : text) {
        const QString one = Names::plain(QString(letter));
        plain += one.size() == 1 ? one[0] : letter;
    }
    QList<QPair<qsizetype, qsizetype>> marks;
    for (const QString &word : Names::plain(words).split(u' ', Qt::SkipEmptyParts)) {
        const auto startsWord = [&](qsizetype at) { return at == 0 || !plain[at - 1].isLetterOrNumber(); };
        for (qsizetype at = plain.indexOf(word); at >= 0; at = plain.indexOf(word, at + 1)) {
            if (startsWord(at))
                marks.append({at, at + word.size()});
        }
    }
    std::ranges::sort(marks);
    // The first word has to be in sight.
    const qsizetype start = marks.isEmpty() || marks[0].first < 24 ? 0 : marks[0].first - 12;
    QString result = start > 0 ? u"…"_s : QString();
    qsizetype from = start;
    for (const auto &[first, last] : std::as_const(marks)) {
        if (first < from)
            continue;
        result += text.sliced(from, first - from).toHtmlEscaped() + u"<b>"_s
            + text.sliced(first, last - first).toHtmlEscaped() + u"</b>"_s;
        from = last;
    }
    return result + text.sliced(from).toHtmlEscaped();
}
