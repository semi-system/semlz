#pragma once

#include "ContactModel.h"
#include "ConversationModel.h"

// Everyone to choose from when something is sent to others: conversations first, the latest on top,
// then whoever is left among the contacts.
class RecipientModel : public RowModel
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(ConversationModel *conversations MEMBER m_conversations WRITE setConversations NOTIFY sourcesChanged REQUIRED)
    Q_PROPERTY(ContactModel *contacts MEMBER m_contacts WRITE setContacts NOTIFY sourcesChanged REQUIRED)
    // Leaves groups out.
    Q_PROPERTY(bool peopleOnly MEMBER m_peopleOnly WRITE setPeopleOnly NOTIFY sourcesChanged)
    // Leaves these keys out.
    Q_PROPERTY(QStringList without MEMBER m_without WRITE setWithout NOTIFY sourcesChanged)
    // With these, as {id, name, avatar}, nobody else is offered.
    Q_PROPERTY(QVariantList members MEMBER m_members WRITE setMembers NOTIFY sourcesChanged)
    // How many can be chosen.
    Q_PROPERTY(int most MEMBER m_most NOTIFY sourcesChanged)
    // Only names that contain every word of it. Those that were chosen stay.
    Q_PROPERTY(QString filter MEMBER m_filter WRITE setFilter NOTIFY filterChanged)
    // Keys, in the order in which they were chosen.
    Q_PROPERTY(QStringList chosen READ chosen NOTIFY chosenChanged)

public:
    enum Role { KeyRole = Qt::UserRole, NameRole, AvatarRole, TickedRole };
    explicit RecipientModel(QObject *parent = nullptr);

    void setConversations(ConversationModel *conversations);
    void setContacts(ContactModel *contacts);
    void setPeopleOnly(bool only);
    void setWithout(const QStringList &keys);
    void setMembers(const QVariantList &members);
    void setFilter(const QString &filter);
    QStringList chosen() const { return m_chosen; }

    // Empty if there is no such row.
    Q_INVOKABLE QString keyAt(int row) const { return m_rows.value(row).key; }
    // Chooses someone, or no longer.
    Q_INVOKABLE void toggle(const QString &key);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

signals:
    void sourcesChanged();
    void filterChanged();
    void chosenChanged();

private:
    struct Row
    {
        QString key, name, avatar;
        bool operator==(const Row &) const = default;
    };
    void select();

    QPointer<ConversationModel> m_conversations;
    QPointer<ContactModel> m_contacts;
    bool m_peopleOnly = false;
    QStringList m_without;
    QVariantList m_members;
    int m_most = 20; // Nobody writes to more at once by hand.
    QString m_filter;
    QStringList m_chosen;
    QList<Row> m_rows;
};
