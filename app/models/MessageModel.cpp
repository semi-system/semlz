#include "MessageModel.h"

#include "ContentText.h"
#include "TimeText.h"

#include <QClipboard>
#include <QGuiApplication>
#include <QUrl>

#include <algorithm>

using namespace Qt::StringLiterals;

// Messages further apart than this do not belong together.
static constexpr qint64 GroupGapMs = 5 * 60 * 1000;

MessageModel::MessageModel(CoreClient *core, QObject *parent) : RowModel(parent), m_core(core)
{
    if (!core)
        return;
    connect(core, &CoreClient::messagesChanged, this,
            [this](const QString &account, const QString &key) {
                if (account != m_account || key != m_conversationKey)
                    return;
                setRows(m_core->messageWindow(account, key));
                markRead();
            });
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (const auto action = m_actions.constFind(request); action != m_actions.constEnd()) {
            const Action what = *action;
            m_actions.erase(action);
            if (errorCode)
                emit actionFailed(what);
        }
        if (const Sending sent = m_sending.take(request); errorCode && !sent.text.isEmpty()) {
            keepDraft(sent.conversation, joined(sent.text, draft(sent.conversation)));
            emit sendFailed(sent.conversation, sent.text);
        }
        if (request != m_loading)
            return;
        // A load that brought nothing means there is nothing more in that direction.
        if (!m_changedWhileLoading && m_direction == Direction::Older)
            m_atOldest = true;
        if (!m_changedWhileLoading && m_direction == Direction::Newer && !m_atNewest) {
            m_atNewest = true;
            setRows(m_core->messageWindow(m_account, m_conversationKey));
        }
        setLoading(0);
    });
}

void MessageModel::setAccount(const QString &account)
{
    if (account == m_account)
        return;
    m_account = account;
    m_conversationKey.clear();
    emit accountChanged();
    emit conversationKeyChanged();
    open();
}

void MessageModel::setConversationKey(const QString &key)
{
    if (key == m_conversationKey)
        return;
    m_conversationKey = key;
    emit conversationKeyChanged();
    open();
}

void MessageModel::open()
{
    clearRows(m_rows);
    m_revealed.clear();
    m_direction = Direction::None;
    m_atOldest = false;
    m_atNewest = true;
    const bool chosen = m_core && !m_account.isEmpty() && !m_conversationKey.isEmpty();
    setLoading(chosen ? m_core->openConversation(m_account, m_conversationKey) : 0);
}

void MessageModel::setReading(bool reading)
{
    if (reading == m_reading)
        return;
    m_reading = reading;
    emit readingChanged();
    markRead();
}

void MessageModel::markRead()
{
    if (m_core && m_reading && !m_rows.isEmpty())
        m_core->markRead(m_account, m_conversationKey);
}

void MessageModel::send(const QString &text, qint64 replyTo)
{
    const QString trimmed = text.trimmed();
    if (m_core && !trimmed.isEmpty() && !m_conversationKey.isEmpty())
        m_sending.insert(m_core->sendText(m_account, m_conversationKey, trimmed, replyTo), {draftName(), trimmed});
}

QString MessageModel::draftName() const
{
    return m_conversationKey.isEmpty() ? QString() : m_account + u' ' + m_conversationKey;
}

void MessageModel::keepDraft(const QString &name, const QString &text)
{
    if (name.isEmpty())
        return;
    if (text.isEmpty())
        m_drafts.remove(name);
    else
        m_drafts.insert(name, text);
}

QString MessageModel::joined(const QString &returned, const QString &typed)
{
    return typed.isEmpty() ? returned : returned + u'\n' + typed;
}

void MessageModel::retry(qint64 localId)
{
    if (m_core)
        m_core->retrySend(m_account, localId);
}

void MessageModel::react(qint64 localId, const QString &icon)
{
    const MessageRow *row = find(localId);
    if (!m_core || !row)
        return;
    const auto same = std::ranges::find(row->reactions, icon, &Reaction::icon);
    const bool again = same != row->reactions.end() && same->mine;
    m_actions.insert(m_core->react(m_account, localId, again ? QString() : icon), Reacting);
}

void MessageModel::recall(qint64 localId)
{
    if (m_core)
        m_actions.insert(m_core->recall(m_account, localId), Recalling);
}

void MessageModel::hide(qint64 localId)
{
    if (m_core)
        m_actions.insert(m_core->hide(m_account, localId), Hiding);
}

void MessageModel::copy(qint64 localId) const
{
    const MessageRow *row = find(localId);
    if (row && !row->body.isEmpty() && (!row->recalled || isRevealed(*row)))
        QGuiApplication::clipboard()->setText(row->body);
}

QVariantMap MessageModel::quoted(qint64 localId) const
{
    const MessageRow *row = find(localId);
    if (!row)
        return {};
    return {{u"localId"_s, localId},
            {u"name"_s, row->outgoing ? u"chính mình"_s : row->senderName},
            {u"text"_s, contentText(row->kind, row->body).simplified()}};
}

const MessageRow *MessageModel::find(qint64 localId) const
{
    const int row = rowOf(localId);
    return row < 0 ? nullptr : &m_rows[row];
}

// Something was said, whether in words or not.
static bool hasContent(const MessageRow &row)
{
    return !row.body.isEmpty() || row.kind != MessageKind::Text;
}

bool MessageModel::isRevealed(const MessageRow &row) const
{
    return hasContent(row) && m_revealed.contains(row.localId);
}

// What stands in the bubble. Files and links have a card of their own.
QString MessageModel::textOf(const MessageRow &row) const
{
    if (row.recalled && !isRevealed(row))
        return RecalledText;
    switch (row.kind) {
    case MessageKind::File:
    case MessageKind::Voice:
        return {};
    default:
        return contentText(row.kind, row.body);
    }
}

void MessageModel::reveal(qint64 localId, bool shown)
{
    const int row = rowOf(localId);
    if (row < 0 || shown == m_revealed.contains(localId))
        return;
    emit aboutToUpdate();
    if (shown)
        m_revealed.insert(localId);
    else
        m_revealed.remove(localId);
    emit dataChanged(index(row), index(row), {BodyRole, RevealedRole});
    emit updated();
}

void MessageModel::loadOlder()

{
    if (!m_core || loading() || m_rows.isEmpty() || m_atOldest)
        return;
    m_direction = Direction::Older;
    m_changedWhileLoading = false;
    setLoading(m_core->loadOlder(m_account, m_conversationKey));
}

void MessageModel::loadNewer()
{
    if (!m_core || loading() || m_rows.isEmpty() || m_atNewest)
        return;
    m_direction = Direction::Newer;
    m_changedWhileLoading = false;
    setLoading(m_core->loadNewer(m_account, m_conversationKey));
}

bool MessageModel::showNewest()
{
    if (!m_core || m_atNewest || m_rows.isEmpty())
        return false;
    m_direction = Direction::None;
    m_reopened = true;
    setLoading(m_core->openConversation(m_account, m_conversationKey));
    return true;
}

void MessageModel::setLoading(quint64 request)
{
    const bool changed = (request != 0) != loading();
    m_loading = request;
    if (changed)
        emit loadingChanged();
}

void MessageModel::setRows(const QList<MessageRow> &oldestFirst)
{
    m_changedWhileLoading = true;
    emit aboutToUpdate();
    if (std::exchange(m_reopened, false)) {
        m_atNewest = true;
        m_atOldest = false;
    } else if (!m_rows.isEmpty() && !oldestFirst.isEmpty()) {
        // Rows that left the window can be loaded again.
        const auto holds = [&](const MessageRow &row) {
            return std::ranges::find(oldestFirst, row.localId, &MessageRow::localId) != oldestFirst.end();
        };
        m_atNewest = m_atNewest && holds(m_rows.first());
        m_atOldest = m_atOldest && holds(m_rows.last());
    }
    QList<MessageRow> newestFirst = oldestFirst;
    std::reverse(newestFirst.begin(), newestFirst.end());
    // How the last loaded row looks depends on the next one, which will be known when it arrives.
    // Showing it before would move everything above it then.
    if (!m_atNewest && newestFirst.size() > 1)
        newestFirst.removeFirst();
    replaceRows(m_rows, newestFirst, [](const MessageRow &row) { return row.localId; });
    announcePlaces();
    emit updated();
}

MessageModel::Place MessageModel::placeOf(qsizetype row) const
{
    const auto dayOf = [](const MessageRow &message) {
        return QDateTime::fromMSecsSinceEpoch(message.timestamp).date();
    };
    // Rows are newest first.
    const auto together = [&](qsizetype older, qsizetype newer) {
        if (older >= m_rows.size() || newer < 0)
            return false;
        const MessageRow &a = m_rows[older];
        const MessageRow &b = m_rows[newer];
        return a.outgoing == b.outgoing && a.senderId == b.senderId
            && b.timestamp - a.timestamp < GroupGapMs && dayOf(a) == dayOf(b);
    };
    return {.first = !together(row + 1, row),
            .last = !together(row, row - 1),
            .newDay = row + 1 >= m_rows.size() || dayOf(m_rows[row + 1]) != dayOf(m_rows[row])};
}

// A new neighbour changes how a row looks although the row itself is the same.
void MessageModel::announcePlaces()
{
    QHash<qint64, Place> places;
    places.reserve(m_rows.size());
    for (qsizetype row = 0; row < m_rows.size(); ++row) {
        const Place place = placeOf(row);
        const auto before = m_places.constFind(m_rows[row].localId);
        if (before != m_places.constEnd() && *before != place)
            emit dataChanged(index(int(row)), index(int(row)), {FirstInGroupRole, LastInGroupRole, DayRole});
        places.insert(m_rows[row].localId, place);
    }
    m_places = std::move(places);
}

int MessageModel::rowOf(qint64 localId) const
{
    const auto row = std::ranges::find(m_rows, localId, &MessageRow::localId);
    return row == m_rows.end() ? -1 : int(row - m_rows.begin());
}

int MessageModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant MessageModel::data(const QModelIndex &index, int role) const
{
    const MessageRow *row = rowAt(m_rows, index);
    if (!row)
        return {};
    switch (role) {
    case LocalIdRole:
        return row->localId;
    case BodyRole:
    case Qt::DisplayRole:
        return textOf(*row);
    case RecalledRole:
        return row->recalled;
    case RevealedRole:
        return isRevealed(*row);
    case RevealableRole:
        return row->recalled && hasContent(*row);
    case SenderNameRole:
        return row->senderName;
    case TimestampRole:
        return row->timestamp;
    case TimeRole:
        return messageTime(row->timestamp);
    case OutgoingRole:
        return row->outgoing;
    case StateRole:
        return int(row->state);
    case SupportedRole:
        return row->kind != MessageKind::Unsupported;
    case KindRole:
        return int(row->kind);
    case NameRole:
        return row->kind == MessageKind::Voice ? u"Tin thoại"_s : row->attachment.name;
    case DetailRole:
        switch (row->kind) {
        case MessageKind::File:
            return fileDetail(row->attachment.name, row->attachment.size);
        case MessageKind::Voice:
        case MessageKind::Video:
            return row->attachment.durationMs ? durationText(row->attachment.durationMs) : QString();
        case MessageKind::Link:
            return QUrl(row->attachment.url).host();
        default:
            return QString();
        }
    case UrlRole:
        return row->attachment.url;
    case QuoteNameRole:
        return row->quote.senderName;
    case QuoteTextRole:
        return row->quote.id.isEmpty() ? QString() : contentText(row->quote.kind, row->quote.text).simplified();
    case ReactionsRole: {
        QVariantList list;
        for (const Reaction &reaction : row->reactions)
            list.append(QVariantMap{{u"icon"_s, reaction.icon},
                                    {u"picture"_s, reactionEmoji(reaction.icon)},
                                    {u"count"_s, reaction.count},
                                    {u"mine"_s, reaction.mine}});
        return list;
    }
    case OnServerRole:
        return row->onServer;
    case AnswerableRole:
        return row->answerable;
    case FirstInGroupRole:
        return placeOf(index.row()).first;
    case LastInGroupRole:
        return placeOf(index.row()).last;
    case DayRole:
        return placeOf(index.row()).newDay ? dayText(row->timestamp, QDateTime::currentDateTime()) : QString();
    }
    return {};
}

QHash<int, QByteArray> MessageModel::roleNames() const
{
    // `messageState`, because `state` is already a property of every QML item.
    return {{LocalIdRole, "localId"},   {BodyRole, "body"},         {SenderNameRole, "senderName"},
            {TimestampRole, "timestamp"}, {TimeRole, "time"},       {OutgoingRole, "outgoing"},
            {StateRole, "messageState"}, {SupportedRole, "supported"},
            {FirstInGroupRole, "firstInGroup"}, {LastInGroupRole, "lastInGroup"}, {DayRole, "day"},
            {RecalledRole, "recalled"}, {RevealedRole, "revealed"}, {RevealableRole, "revealable"},
            {KindRole, "kind"},         {NameRole, "attachmentName"}, {DetailRole, "attachmentDetail"},
            {UrlRole, "url"},           {QuoteNameRole, "quoteName"}, {QuoteTextRole, "quoteText"},
            {ReactionsRole, "reactions"}, {OnServerRole, "onServer"}, {AnswerableRole, "answerable"}};
}
