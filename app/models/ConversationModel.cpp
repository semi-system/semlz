#include "ConversationModel.h"

#include "TimeText.h"

#include <algorithm>

ConversationModel::ConversationModel(CoreClient *core, QObject *parent)
    : RowModel(parent), m_core(core)
{
    if (!core)
        return;
    connect(core, &CoreClient::conversationsChanged, this, [this](const QString &account) {
        if (account == m_account)
            refresh();
    });
}

void ConversationModel::setAccount(const QString &account)
{
    if (account == m_account)
        return;
    m_account = account;
    clearRows(m_rows);
    emit accountChanged();
    refresh();
}

void ConversationModel::setRows(const QList<ConversationRow> &rows)
{
    replaceRows(m_rows, rows, [](const ConversationRow &row) { return row.key; });
    ++m_revision;
    emit updated();
}

int ConversationModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant ConversationModel::data(const QModelIndex &index, int role) const
{
    const ConversationRow *row = rowAt(m_rows, index);
    if (!row)
        return {};
    switch (role) {
    case KeyRole:
        return row->key;
    case TitleRole:
    case Qt::DisplayRole:
        return row->title;
    case PreviewRole:
        return row->preview;
    case TimestampRole:
        return row->timestamp;
    case TimeRole:
        return listTime(row->timestamp, QDateTime::currentDateTime());
    case UnreadRole:
        return row->unread;
    }
    return {};
}

QHash<int, QByteArray> ConversationModel::roleNames() const
{
    return {{KeyRole, "key"},
            {TitleRole, "title"},
            {PreviewRole, "preview"},
            {TimestampRole, "timestamp"},
            {TimeRole, "time"},
            {UnreadRole, "unread"}};
}

void ConversationModel::refresh()
{
    if (m_core)
        setRows(m_core->conversations(m_account));
}

QString ConversationModel::titleOf(const QString &key) const
{
    const auto row = std::ranges::find(m_rows, key, &ConversationRow::key);
    return row == m_rows.end() ? QString() : row->title;
}
