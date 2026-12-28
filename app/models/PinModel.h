#pragma once

#include "MessageModel.h"

#include <QVariantList>

// Messages that everyone in the open conversation keeps in sight.
class PinModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // In the order of the server: `id`, `what` ("message", "note" or "poll"), `name` of who wrote it, `text`, and `creator`
    // and `time` of the pin.
    Q_PROPERTY(QVariantList pins READ pins NOTIFY pinsChanged)
    // A change is under way.
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)

public:
    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QVariantList pins() const { return m_shown; }
    bool busy() const { return m_change != 0; }

    // Goes to the message of the pin with this place in the list, or has the board shown.
    Q_INVOKABLE void open(int place);
    // Of the board of a group: `item` as in Board.items.
    Q_INVOKABLE void pinItem(bool isPoll, const QString &item);
    Q_INVOKABLE void putFirst(const QString &id);
    Q_INVOKABLE void pin(qint64 localId);
    Q_INVOKABLE void release(const QString &id);

signals:
    void messagesChanged();
    void pinsChanged();
    void busyChanged();
    void failed();
    void boardWanted();

private:
    void load();
    void show(const QList<PinRow> &pins);
    void change(quint64 request);

    QPointer<MessageModel> m_messages;
    QList<PinRow> m_pins;
    QVariantList m_shown;
    quint64 m_request = 0;
    quint64 m_change = 0;
    QString m_changed; // the conversation
};
