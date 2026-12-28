#pragma once

#include "ContactModel.h"
#include "MessageModel.h"

#include <QVariantList>

// Polls and notes of the group whose conversation is open.
class Board : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // For the names of those who voted.
    Q_PROPERTY(ContactModel *contacts MEMBER m_contacts NOTIFY contactsChanged REQUIRED)
    // Whether `items` are looked at, and have to be known.
    Q_PROPERTY(bool open READ isOpen WRITE setOpen NOTIFY openChanged)
    // Each is a `poll`, by its id, or a `note` with `text`, `by`, `time`, and whether it is `ours`.
    Q_PROPERTY(QVariantList items READ items NOTIFY itemsChanged)
    // By id, as far as they were asked for: `question`, `options` with `id`, `text`, `votes`, `share` of all from 0 to 1,
    // `ours` and `names`; `voters`, `several`, `extendable`, `anonymous`, `hidden` for now, `closed`, `until` in words
    // or empty, and `ours`.
    Q_PROPERTY(QVariantMap polls READ polls NOTIFY pollsChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY itemsChanged)
    // Something is being asked of the server.
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)

public:
    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    bool isOpen() const { return m_open; }
    void setOpen(bool open);
    QVariantList items() const { return m_items; }
    QVariantMap polls() const { return m_polls; }
    bool loading() const { return m_request != 0; }
    bool busy() const { return !m_acts.isEmpty(); }

    // Has the poll loaded, unless it is known.
    Q_INVOKABLE void ask(const QString &poll);
    // `closes` in ms, or 0.
    Q_INVOKABLE void createPoll(const QString &question, const QStringList &options, bool several, bool extendable,
                                bool anonymous, bool hidden, qint64 closes);
    // Chooses an answer, or no longer.
    Q_INVOKABLE void choose(const QString &poll, const QString &option);
    Q_INVOKABLE void addOption(const QString &poll, const QString &text);
    Q_INVOKABLE void closePoll(const QString &poll);
    // Shows it at the end of the conversation again. Everybody hears of it.
    Q_INVOKABLE void sharePoll(const QString &poll);
    // A new one if `note` is empty.
    Q_INVOKABLE void saveNote(const QString &note, const QString &text);
    Q_INVOKABLE void removeNote(const QString &note);

signals:
    void messagesChanged();
    void contactsChanged();
    void openChanged();
    void itemsChanged();
    void pollsChanged();
    void busyChanged();
    void done();
    void failed();

private:
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }
    // Of the open conversation, or empty.
    QString group() const;
    void load();
    void load(qint64 poll);
    void forget();
    void take(const PollState &poll);
    QList<qint64> chosen(const QString &poll) const;
    void start(quint64 request);

    QPointer<MessageModel> m_messages;
    QPointer<ContactModel> m_contacts;
    bool m_open = false;
    QVariantList m_items;
    QVariantMap m_polls;
    quint64 m_request = 0;
    QHash<quint64, qint64> m_asked; // by request: the poll
    QSet<quint64> m_acts;
};
