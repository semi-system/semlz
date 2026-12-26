#include "MessageModel.h"

#include "TimeText.h"

#include <algorithm>

MessageModel::MessageModel(CoreClient *core, QObject *parent) : RowModel(parent), m_core(core)
{
    if (!core)
        return;
    connect(core, &CoreClient::messagesChanged, this,
            [this](const QString &account, const QString &key) {
                if (account == m_account && key == m_conversationKey)
                    setRows(m_core->messageWindow(account, key));
            });
    connect(core, &CoreClient::commandDone, this, [this](quint64 request) {
        if (request != m_loading)
            return;
        // A load that brought nothing means there is nothing more in that direction.
        if (!m_changedWhileLoading && m_direction == Direction::Older)
            m_atOldest = true;
        if (!m_changedWhileLoading && m_direction == Direction::Newer)
            m_atNewest = true;
        setLoading(0);
    });
}

void MessageModel::setAccount(const QString &account)
{
    if (account == m_account)
        return;
    m_account = account;
    emit accountChanged();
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
    m_direction = Direction::None;
    m_atOldest = false;
    m_atNewest = true;
    const bool chosen = m_core && !m_account.isEmpty() && !m_conversationKey.isEmpty();
    setLoading(chosen ? m_core->openConversation(m_account, m_conversationKey) : 0);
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
    m_atOldest = false;
    m_atNewest = true;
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
    if (!m_rows.isEmpty() && !oldestFirst.isEmpty()) {
        // Rows that left the window can be loaded again.
        const auto holds = [&](const MessageRow &row) {
            return std::ranges::find(oldestFirst, row.localId, &MessageRow::localId) != oldestFirst.end();
        };
        m_atNewest = m_atNewest && holds(m_rows.first());
        m_atOldest = m_atOldest && holds(m_rows.last());
    }
    QList<MessageRow> newestFirst = oldestFirst;
    std::reverse(newestFirst.begin(), newestFirst.end());
    replaceRows(m_rows, newestFirst, [](const MessageRow &row) { return row.localId; });
    emit updated();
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
        return row->body;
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
        return row->supported;
    }
    return {};
}

QHash<int, QByteArray> MessageModel::roleNames() const
{
    // `messageState`, because `state` is already a property of every QML item.
    return {{LocalIdRole, "localId"},   {BodyRole, "body"},         {SenderNameRole, "senderName"},
            {TimestampRole, "timestamp"}, {TimeRole, "time"},       {OutgoingRole, "outgoing"},
            {StateRole, "messageState"}, {SupportedRole, "supported"}};
}
