#pragma once

#include "MessageModel.h"

#include <QVariantList>

// Texts that are to be sent later in the open conversation.
class LaterModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // The next one first: `id`, `text`, `when` in words, and `missed` if its time has passed without a chance.
    Q_PROPERTY(QVariantList waiting READ waiting NOTIFY waitingChanged)
    Q_PROPERTY(int missed READ missed NOTIFY waitingChanged)

public:
    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QVariantList waiting() const { return m_waiting; }
    int missed() const { return m_missed; }

    Q_INVOKABLE void sendNow(qint64 id);
    Q_INVOKABLE void remove(qint64 id);

signals:
    void messagesChanged();
    void waitingChanged();

private:
    void load();
    void show(const QList<LaterRow> &later);

    QPointer<MessageModel> m_messages;
    QVariantList m_waiting;
    int m_missed = 0;
    quint64 m_request = 0;
};
