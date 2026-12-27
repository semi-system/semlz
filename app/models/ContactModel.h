#pragma once

#include "CoreClient.h"
#include "RowModel.h"

#include <QPointer>
#include <QtQmlIntegration/qqmlintegration.h>

// Everyone the account can write to, sorted by name.
class ContactModel : public RowModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    // Only names that contain every word of it are listed. Accents do not matter.
    Q_PROPERTY(QString filter READ filter WRITE setFilter NOTIFY filterChanged)
    // Which of them are listed.
    Q_PROPERTY(Kind kind READ kind WRITE setKind NOTIFY filterChanged)
    // The place for our own notes, or empty.
    Q_PROPERTY(QString notesKey READ notesKey NOTIFY updated)
    // Changes with every update. Read it to have `nameOf` looked up again.
    Q_PROPERTY(int revision READ revision NOTIFY updated)

public:
    enum Kind { Everyone, Friends, Groups };
    Q_ENUM(Kind)
    enum Role { KeyRole = Qt::UserRole, NameRole, GroupRole, AvatarRole };

    explicit ContactModel(CoreClient *core = nullptr, QObject *parent = nullptr);

    void setAccount(const QString &account);
    QString filter() const { return m_filter; }
    void setFilter(const QString &filter);
    Kind kind() const { return m_kind; }
    void setKind(Kind kind);
    int revision() const { return m_revision; }
    QString notesKey() const;

    // Empty if nobody has that key.
    Q_INVOKABLE QString nameOf(const QString &key) const;
    // For an Avatar. Empty if there is no picture.
    Q_INVOKABLE QString avatarOf(const QString &key) const;
    // Of all, whatever the filter.
    QStringList allKeys() const;

    void setContacts(const QList<ContactRow> &contacts);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

signals:
    void filterChanged();
    void updated();

private:
    void refresh();
    void select();

    QPointer<CoreClient> m_core;
    QList<ContactRow> m_all;
    QList<ContactRow> m_rows;
    QString m_account;
    QString m_filter;
    Kind m_kind = Everyone;
    int m_revision = 0;
};
