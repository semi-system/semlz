#include "ConversationModel.h"

#include "ContentText.h"
#include "PictureProvider.h"
#include "TimeText.h"

#include <algorithm>

using namespace Qt::StringLiterals;

// On one line, and with the writer where it is not obvious.
static QString previewOf(const ConversationRow &row)
{
    const QString text = row.previewRecalled ? RecalledText : contentText(row.previewKind, row.preview).simplified();
    if (row.previewOutgoing)
        return u"Bạn: "_s + text;
    const bool group = row.key.startsWith(u"g:");
    return group && !row.previewSender.isEmpty() ? row.previewSender + u": "_s + text : text;
}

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
        return previewOf(*row);
    case TimestampRole:
        return row->timestamp;
    case TimeRole:
        return listTime(row->timestamp, QDateTime::currentDateTime());
    case UnreadRole:
        return row->unread;
    case AvatarRole:
        return PictureProvider::source(m_account, row->avatar);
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
            {UnreadRole, "unread"},
            {AvatarRole, "avatar"}};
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

QString ConversationModel::avatarOf(const QString &key) const
{
    const auto row = std::ranges::find(m_rows, key, &ConversationRow::key);
    return row == m_rows.end() ? QString() : PictureProvider::source(m_account, row->avatar);
}
