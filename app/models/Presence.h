#pragma once

#include "MessageModel.h"

#include <QTimer>

// When friends were here last. Asking says nothing about ourselves: what others learn is a setting of the account.
class Presence : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // Nothing is asked for while this is off.
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
    // Changes whenever something may be different. Read it to have the functions called again.
    Q_PROPERTY(int revision READ revision NOTIFY updated)

public:
    explicit Presence(QObject *parent = nullptr);

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    bool active() const { return m_active; }
    void setActive(bool active);
    int revision() const { return m_revision; }

    // Of the person whose conversation that is. False for groups.
    Q_INVOKABLE bool isHere(const QString &conversationKey) const;
    // "Here now", "20 minutes ago", or nothing.
    Q_INVOKABLE QString text(const QString &conversationKey) const;

signals:
    void messagesChanged();
    void activeChanged();
    void updated();

private:
    void ask();
    void forget();
    void changed();
    qint64 minutesSince(const QString &conversationKey) const; // or -1

    QPointer<MessageModel> m_messages;
    QTimer m_again;
    bool m_active = false;
    int m_revision = 0;
    quint64 m_request = 0;
    QHash<QString, qint64> m_seen; // by id
};
