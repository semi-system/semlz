#include "Board.h"

#include "Language.h"
#include "TimeText.h"

using namespace Qt::StringLiterals;

void Board::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!core())
        return;
    connect(messages, &MessageModel::conversationKeyChanged, this, &Board::forget);
    connect(messages, &MessageModel::accountChanged, this, &Board::forget);
    connect(core(), &CoreClient::remindersChanged, this, [this](const QString &account) {
        if (!m_messages || account != m_messages->account())
            return;
        load();
        // Those that are over stay as they are.
        for (auto poll = m_polls.cbegin(); poll != m_polls.cend(); ++poll) {
            if (!poll->toMap()[u"closed"_s].toBool())
                load(poll.key().toLongLong());
        }
    });
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_request) {
            m_request = 0;
            QVariantList items;
            const QDateTime now = QDateTime::currentDateTime();
            const QList<BoardEntry> entries = errorCode ? QList<BoardEntry>() : core()->takeBoard(request);
            for (const BoardEntry &entry : entries) {
                if (entry.poll.id) {
                    take(entry.poll);
                    items.append(QVariantMap{{u"poll"_s, QString::number(entry.poll.id)}});
                } else {
                    items.append(QVariantMap{{u"note"_s, entry.note},
                                             {u"text"_s, entry.text},
                                             {u"ours"_s, entry.ours},
                                             {u"by"_s, m_contacts && !entry.ours ? m_contacts->nameOf(u"d:"_s + entry.creator) : QString()},
                                             {u"time"_s, entry.created ? listTime(entry.created, now) : QString()}});
                }
            }
            if (!errorCode)
                m_items = items;
            emit itemsChanged();
        } else if (const auto asked = m_asked.constFind(request); asked != m_asked.constEnd()) {
            m_asked.erase(asked);
            if (!errorCode)
                take(core()->takePoll(request));
        } else if (m_acts.remove(request)) {
            emit busyChanged();
            errorCode ? emit failed() : emit done();
        }
    });
}

QString Board::group() const
{
    const QString key = m_messages ? m_messages->conversationKey() : QString();
    return key.startsWith(u"g:") ? key.sliced(2) : QString();
}

void Board::setOpen(bool open)
{
    if (open == m_open)
        return;
    m_open = open;
    emit openChanged();
    load();
}

void Board::load()
{
    if (!m_open || !core() || group().isEmpty())
        return;
    m_request = core()->loadBoard(m_messages->account(), group());
    emit itemsChanged();
}

void Board::load(qint64 poll)
{
    if (core() && std::ranges::find(m_asked, poll) == m_asked.end())
        m_asked.insert(core()->loadPoll(m_messages->account(), poll), poll);
}

void Board::forget()
{
    m_request = 0;
    m_asked.clear();
    m_items.clear();
    m_polls.clear();
    emit itemsChanged();
    emit pollsChanged();
    load();
}

void Board::ask(const QString &poll)
{
    if (!m_polls.contains(poll))
        load(poll.toLongLong());
}

void Board::take(const PollState &poll)
{
    const bool voted = std::ranges::any_of(poll.options, &PollOption::ours);
    const bool hidden = poll.rules.hidden && !voted && !poll.closed && !poll.ours;
    int all = 0;
    for (const PollOption &option : poll.options)
        all += option.votes;
    QVariantList options;
    for (const PollOption &option : poll.options) {
        QStringList names;
        if (option.ours)
            names.append(words(u"poll.you"_s));
        for (const QString &voter : option.voters) {
            if (const QString name = m_contacts ? m_contacts->nameOf(u"d:"_s + voter) : QString(); !name.isEmpty())
                names.append(name);
        }
        if (const int others = option.votes - int(names.size()); others > 0 && !names.isEmpty())
            names.append(words(u"poll.others"_s, {{u"count"_s, others}}));
        options.append(QVariantMap{{u"id"_s, QString::number(option.id)},
                                   {u"text"_s, option.text},
                                   {u"votes"_s, option.votes},
                                   {u"share"_s, all && !hidden ? double(option.votes) / all : 0},
                                   {u"ours"_s, option.ours},
                                   {u"names"_s, poll.rules.anonymous || hidden ? QString() : names.join(u", "_s)}});
    }
    const QVariantMap next{{u"question"_s, poll.question},
                           {u"options"_s, options},
                           {u"voters"_s, poll.voters},
                           {u"several"_s, poll.rules.several},
                           {u"extendable"_s, poll.rules.extendable},
                           {u"anonymous"_s, poll.rules.anonymous},
                           {u"hidden"_s, hidden},
                           {u"closed"_s, poll.closed},
                           {u"until"_s, poll.rules.closes ? momentText(poll.rules.closes, QDateTime::currentDateTime()) : QString()},
                           {u"ours"_s, poll.ours}};
    const QString id = QString::number(poll.id);
    if (!poll.id || m_polls.value(id).toMap() == next)
        return;
    m_polls.insert(id, next);
    emit pollsChanged();
}

QList<qint64> Board::chosen(const QString &poll) const
{
    QList<qint64> chosen;
    for (const QVariant &option : m_polls.value(poll).toMap()[u"options"_s].toList()) {
        if (option.toMap()[u"ours"_s].toBool())
            chosen.append(option.toMap()[u"id"_s].toString().toLongLong());
    }
    return chosen;
}

void Board::start(quint64 request)
{
    m_acts.insert(request);
    emit busyChanged();
}

void Board::createPoll(const QString &question, const QStringList &options, bool several, bool extendable, bool anonymous,
                       bool hidden, qint64 closes)
{
    if (!group().isEmpty())
        start(core()->createPoll(m_messages->account(), group(), question, options,
                                 {.several = several, .extendable = extendable, .anonymous = anonymous, .hidden = hidden, .closes = closes}));
}

void Board::choose(const QString &poll, const QString &option)
{
    if (group().isEmpty() || busy())
        return;
    const qint64 id = option.toLongLong();
    QList<qint64> now = chosen(poll);
    if (!now.removeOne(id)) {
        if (!m_polls.value(poll).toMap()[u"several"_s].toBool())
            now.clear();
        now.append(id);
    }
    start(core()->vote(m_messages->account(), group(), poll.toLongLong(), now));
}

void Board::addOption(const QString &poll, const QString &text)
{
    if (!group().isEmpty())
        start(core()->addPollOption(m_messages->account(), group(), poll.toLongLong(), text, chosen(poll)));
}

void Board::closePoll(const QString &poll)
{
    if (!group().isEmpty())
        start(core()->closePoll(m_messages->account(), group(), poll.toLongLong()));
}

void Board::sharePoll(const QString &poll)
{
    if (!group().isEmpty() && !busy())
        start(core()->sharePoll(m_messages->account(), group(), poll.toLongLong()));
}

void Board::saveNote(const QString &note, const QString &text)
{
    if (!group().isEmpty())
        start(core()->saveNote(m_messages->account(), group(), note, text));
}

void Board::removeNote(const QString &note)
{
    if (!group().isEmpty())
        start(core()->removeNote(m_messages->account(), group(), note));
}
