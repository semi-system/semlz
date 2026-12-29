#pragma once

#include "CoreClient.h"

#include <QHash>
#include <QPointer>
#include <QVariantList>
#include <QtQmlIntegration/qqmlintegration.h>

// The accounts on this machine, and which of them is shown. The others keep working.
class AccountController : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    // Empty while nobody is signed in on this machine.
    Q_PROPERTY(QString current READ current WRITE setCurrent NOTIFY currentChanged)
    // The properties of the current account.
    Q_PROPERTY(QString name READ name NOTIFY changed)
    // The key of a conversation with them, as others see it.
    Q_PROPERTY(QString ownKey READ ownKey NOTIFY changed)
    Q_PROPERTY(Status status READ status NOTIFY changed)
    Q_PROPERTY(int unread READ unread NOTIFY changed)
    // False while the conversations of a new account are on their way.
    Q_PROPERTY(bool complete READ complete NOTIFY changed)
    // Kept by the service for all devices of the account. Unknown until `loadSettings` has asked.
    Q_PROPERTY(bool settingsKnown READ settingsKnown NOTIFY settingsChanged)
    // By the names of the service, see im-auth/src/settings.rs.
    Q_PROPERTY(QVariantMap settings READ settings NOTIFY settingsChanged)
    // Every account as { account, name, unread }.
    Q_PROPERTY(QVariantList all READ all NOTIFY allChanged)
    // Whether the system has no key store, so that keys lie in a file.
    Q_PROPERTY(bool keysInFile READ keysInFile CONSTANT)

public:
    // The same order as in AccountRow.
    enum Status { Connecting, Online, Offline, Expired, Unavailable };
    Q_ENUM(Status)
    enum Task { SigningOut, Deleting, Reopening, ChangingSettings };
    Q_ENUM(Task)

    // Remembers in `settingsFile` which account was shown last, if a file is given.
    explicit AccountController(CoreClient *core = nullptr, const QString &settingsFile = {},
                               QObject *parent = nullptr);

    QString current() const { return m_row.id; }
    void setCurrent(const QString &account);
    QString name() const { return m_row.name; }
    QString ownKey() const { return QStringLiteral("d:") + m_row.person; }
    Status status() const { return Status(m_row.status); }
    int unread() const { return int(m_row.unread); }
    bool complete() const { return m_row.complete; }
    QVariantList all() const;
    bool keysInFile() const { return m_core && m_core->keysInFile(); }

    // All of these are about the current account.
    Q_INVOKABLE void signOut();
    Q_INVOKABLE void deleteData();
    Q_INVOKABLE void reopen();
    Q_INVOKABLE void loadSettings();
    Q_INVOKABLE void changeSetting(const QString &name, int value);
    bool settingsKnown() const { return m_settings.known; }
    QVariantMap settings() const { return m_settings.values; }

signals:
    void currentChanged();
    void changed();
    void allChanged();
    void settingsChanged();
    void failed(Task task);

private:
    void refresh(const QString &wanted);

    QPointer<CoreClient> m_core;
    QString m_settingsFile;
    QList<AccountRow> m_rows;
    AccountRow m_row;
    QHash<quint64, Task> m_tasks;
    AccountSettings m_settings;
    quint64 m_settingsRequest = 0;
};
