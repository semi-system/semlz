#include "ContactModel.h"

#include "PictureProvider.h"

#include <algorithm>

// Lower case without accents.
static QString plain(const QString &text)
{
    QString result;
    for (const QChar character : text.normalized(QString::NormalizationForm_D).toLower()) {
        if (character.category() != QChar::Mark_NonSpacing)
            result.append(character == u'đ' ? QChar(u'd') : character);
    }
    return result;
}

ContactModel::ContactModel(CoreClient *core, QObject *parent) : RowModel(parent), m_core(core)
{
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
    const QStringList words = plain(m_filter).split(u' ', Qt::SkipEmptyParts);
    QList<ContactRow> chosen = m_all;
    chosen.removeIf([&](const ContactRow &contact) {
        const QString name = plain(contact.name);
        return !std::ranges::all_of(words, [&](const QString &word) { return name.contains(word); });
    });
    replaceRows(m_rows, chosen, [](const ContactRow &row) { return row.key; });
}

QString ContactModel::nameOf(const QString &key) const
{
    const auto found = std::ranges::find(m_all, key, &ContactRow::key);
    return found == m_all.end() ? QString() : found->name;
}

QString ContactModel::avatarOf(const QString &key) const
{
    const auto found = std::ranges::find(m_all, key, &ContactRow::key);
    return found == m_all.end() ? QString() : PictureProvider::source(m_account, found->avatar);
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
        return row->name;
    case GroupRole:
        return row->key.startsWith(u"g:");
    case AvatarRole:
        return PictureProvider::source(m_account, row->avatar);
    }
    return {};
}

QHash<int, QByteArray> ContactModel::roleNames() const
{
    return {{KeyRole, "key"}, {NameRole, "name"}, {GroupRole, "group"}, {AvatarRole, "avatar"}};
}
