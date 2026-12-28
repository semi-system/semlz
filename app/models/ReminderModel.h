#pragma once

#include "MessageModel.h"

#include <QVariantList>

// What everyone in the open conversation is reminded of.
class ReminderModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // Those still to come, the next one first: `id`, `title`, `repeat` in words or empty, `moment` as in a
    // message, `start` in ms, `kind` as below, and of a group `yes` and `no`, how many come, and `answer`, ours: 0 none, 1 yes, 2 no.
    Q_PROPERTY(QVariantList coming READ coming NOTIFY comingChanged)
    // A change is under way.
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)

public:
    // The same order as in the engine.
    enum Repeat { Never, Daily, Weekly, Monthly };
    Q_ENUM(Repeat)

    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QVariantList coming() const { return m_coming; }
    bool busy() const { return m_change != 0; }

    // In ms, from "28/12/2026" and "9:00". 0 if that is no time or has passed.
    Q_INVOKABLE static qint64 timeOf(const QString &day, const QString &time);
    Q_INVOKABLE static QString inWords(qint64 time);
    Q_INVOKABLE static QString dayOf(qint64 time);
    // The next full hour.
    Q_INVOKABLE static qint64 soon();

    Q_INVOKABLE void create(const QString &title, qint64 time, Repeat repeat);
    Q_INVOKABLE void change(const QString &id, const QString &title, qint64 time, Repeat repeat);
    // Only in a group.
    Q_INVOKABLE void answer(const QString &id, bool comes);
    Q_INVOKABLE void remove(const QString &id);

signals:
    void messagesChanged();
    void comingChanged();
    void busyChanged();
    void done();
    void failed();

private:
    void load();
    void show(const QList<ReminderRow> &reminders);
    void wait(quint64 request);

    QPointer<MessageModel> m_messages;
    QVariantList m_coming;
    quint64 m_request = 0;
    quint64 m_change = 0;
};
