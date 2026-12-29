#include "RecipientModel.h"

#include "Names.h"

using namespace Qt::StringLiterals;

RecipientModel::RecipientModel(QObject *parent) : RowModel(parent)
{
}

void RecipientModel::setConversations(ConversationModel *conversations)
{
    m_conversations = conversations;
    if (conversations)
        connect(conversations, &ConversationModel::updated, this, &RecipientModel::select);
    select();
    emit sourcesChanged();
}

void RecipientModel::setContacts(ContactModel *contacts)
{
    m_contacts = contacts;
    if (contacts)
        connect(contacts, &ContactModel::updated, this, &RecipientModel::select);
    select();
    emit sourcesChanged();
}

void RecipientModel::setPeopleOnly(bool only)
{
    m_peopleOnly = only;
    select();
    emit sourcesChanged();
}

void RecipientModel::setWithout(const QStringList &keys)
{
    m_without = keys;
    select();
    emit sourcesChanged();
}

void RecipientModel::setMembers(const QVariantList &members)
{
    m_members = members;
    select();
    emit sourcesChanged();
}

void RecipientModel::setFilter(const QString &filter)
{
    if (filter == m_filter)
        return;
    m_filter = filter;
    select();
    emit filterChanged();
}

void RecipientModel::select()
{
    const QStringList words = Names::plain(m_filter).split(u' ', Qt::SkipEmptyParts);
    QList<Row> rows;
    QSet<QString> known;
    const auto offer = [&](const QString &key, const QString &name, const QString &avatar) {
        if (name.isEmpty() || known.contains(key) || (m_peopleOnly && key.startsWith(u"g:")) || m_without.contains(key))
            return;
        known.insert(key);
        const QString plain = Names::plain(name);
        if (std::ranges::all_of(words, [&](const QString &word) { return plain.contains(word); }))
            rows.append({key, name, avatar});
    };
    for (const QVariant &member : std::as_const(m_members)) {
        const QVariantMap person = member.toMap();
        offer(u"d:"_s + person[u"id"_s].toString(), person[u"name"_s].toString(), person[u"avatar"_s].toString());
    }
    if (m_conversations) {
        for (const QString &key : m_conversations->allKeys())
            offer(key, m_conversations->titleOf(key), m_conversations->avatarOf(key));
    }
    if (m_contacts) {
        for (const QString &key : m_contacts->allKeys())
            offer(key, m_contacts->nameOf(key), m_contacts->avatarOf(key));
    }
    replaceRows(m_rows, rows, [](const Row &row) { return row.key; });
}

void RecipientModel::toggle(const QString &key)
{
    if (!m_chosen.removeOne(key)) {
        if (m_chosen.size() >= m_most)
            return;
        m_chosen.append(key);
    }
    for (qsizetype row = 0; row < m_rows.size(); ++row) {
        if (m_rows[row].key == key)
            emit dataChanged(index(int(row)), index(int(row)), {TickedRole});
    }
    emit chosenChanged();
}

int RecipientModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant RecipientModel::data(const QModelIndex &index, int role) const
{
    const Row *row = rowAt(m_rows, index);
    if (!row)
        return {};
    switch (role) {
    case KeyRole:
        return row->key;
    case NameRole:
    case Qt::DisplayRole:
        return row->name;
    case AvatarRole:
        return row->avatar;
    case TickedRole:
        return m_chosen.contains(row->key);
    }
    return {};
}

QHash<int, QByteArray> RecipientModel::roleNames() const
{
    return {{KeyRole, "key"}, {NameRole, "name"}, {AvatarRole, "avatar"}, {TickedRole, "ticked"}};
}
