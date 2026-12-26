#pragma once

#include "CoreClient.h"

#include <QPointer>
#include <QtQmlIntegration/qqmlintegration.h>

// The account that is shown. Others keep working in the background.
class AccountController : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    // Empty while nobody is signed in on this machine.
    Q_PROPERTY(QString current READ current WRITE setCurrent NOTIFY currentChanged)
    Q_PROPERTY(QString name READ name NOTIFY changed)
    Q_PROPERTY(Status status READ status NOTIFY changed)
    Q_PROPERTY(int unread READ unread NOTIFY changed)
    // False while the conversations of a new account are on their way.
    Q_PROPERTY(bool complete READ complete NOTIFY changed)
    // Whether the system has no key store, so that keys lie in a file.
    Q_PROPERTY(bool keysInFile READ keysInFile CONSTANT)

public:
    // The same order as in AccountRow.
    enum Status { Connecting, Online, Offline, Expired, Unavailable };
    Q_ENUM(Status)

    explicit AccountController(CoreClient *core = nullptr, QObject *parent = nullptr);

    QString current() const { return m_row.id; }
    void setCurrent(const QString &account);
    QString name() const { return m_row.name; }
    Status status() const { return Status(m_row.status); }
    int unread() const { return int(m_row.unread); }
    bool complete() const { return m_row.complete; }
    bool keysInFile() const { return m_core && m_core->keysInFile(); }

    Q_INVOKABLE void signOut(bool deleteData);

signals:
    void currentChanged();
    void changed();

private:
    void refresh(const QString &wanted);

    QPointer<CoreClient> m_core;
    AccountRow m_row;
};
