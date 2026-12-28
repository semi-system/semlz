#include "ContactModel.h"

#include "ContentText.h"
#include "Names.h"
#include "PictureProvider.h"

#include <algorithm>

ContactModel::ContactModel(CoreClient *core, QObject *parent) : RowModel(parent), m_core(core)
{
    connect(&Language::instance(), &Language::changed, this, [this] {
        ++m_revision;
        emit updated();
    });
    if (!core)
        return;
    connect(core, &CoreClient::contactsChanged, this, [this](const QString &account) {
        if (account == m_account)
            refresh();
    });
}

void ContactModel::setAccount(const QString &account)
{
    if (account == m_account)
        return;
    m_account = account;
    clearRows(m_rows);
    refresh();
}

void ContactModel::setFilter(const QString &filter)
{
    if (filter == m_filter)
        return;
    m_filter = filter;
    emit filterChanged();
    select();
}

void ContactModel::setKind(Kind kind)
{
    if (kind == m_kind)
        return;
    m_kind = kind;
    emit filterChanged();
    select();
}

void ContactModel::refresh()
{
    if (m_core)
        setContacts(m_core->contacts(m_account));
}

void ContactModel::setContacts(const QList<ContactRow> &contacts)
{
    m_all = contacts;
    select();
    ++m_revision;
    emit updated();
}

void ContactModel::select()
{
    const QStringList words = Names::plain(m_filter).split(u' ', Qt::SkipEmptyParts);
    QList<ContactRow> chosen = m_all;
    chosen.removeIf([&](const ContactRow &contact) {
        if (m_kind != Everyone && contact.key.startsWith(u"g:") != (m_kind == Groups))
            return true;
        const QString name = Names::plain(nameText(contact.name));
        return !std::ranges::all_of(words, [&](const QString &word) { return name.contains(word); });
    });
    replaceRows(m_rows, chosen, [](const ContactRow &row) { return row.key; });
}

QString ContactModel::nameOf(const QString &key) const
{
    const auto found = std::ranges::find(m_all, key, &ContactRow::key);
    return found == m_all.end() ? QString() : nameText(found->name);
}

QString ContactModel::avatarOf(const QString &key) const
{
    const auto found = std::ranges::find(m_all, key, &ContactRow::key);
    return found == m_all.end() ? QString() : PictureProvider::face(m_account, found->name, found->avatar);
}

QString ContactModel::notesKey() const
{
    const auto notes = std::ranges::find_if(m_all, [](const ContactRow &row) { return isOwnNotes(row.name); });
    return notes == m_all.end() ? QString() : notes->key;
}

QStringList ContactModel::allKeys() const
{
    QStringList keys;
    for (const ContactRow &row : m_all)
        keys.append(row.key);
    return keys;
}

int ContactModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant ContactModel::data(const QModelIndex &index, int role) const
{
    const ContactRow *row = rowAt(m_rows, index);
    if (!row)
        return {};
    switch (role) {
    case KeyRole:
        return row->key;
    case NameRole:
    case Qt::DisplayRole:
        return nameText(row->name);
    case GroupRole:
        return row->key.startsWith(u"g:");
    case AvatarRole:
        return PictureProvider::face(m_account, row->name, row->avatar);
    }
    return {};
}

QHash<int, QByteArray> ContactModel::roleNames() const
{
    return {{KeyRole, "key"}, {NameRole, "name"}, {GroupRole, "group"}, {AvatarRole, "avatar"}};
}
