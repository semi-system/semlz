#pragma once

#include <QList>
#include <QObject>
#include <QStringList>

#include <memory>

struct ConversationRow
{
    QString key;
    QString title;
    QString preview;
    qint64 timestamp = 0;
    quint32 unread = 0;

    bool operator==(const ConversationRow &) const = default;
};

struct MessageRow
{
    enum State { Sending, Sent, Failed, Uncertain };

    qint64 localId = 0;
    QString senderName;
    QString body;
    qint64 timestamp = 0;
    bool outgoing = false;
    bool supported = true;
    State state = Sent;

    bool operator==(const MessageRow &) const = default;
};

// The interface's view of the Rust engine. Lives on the GUI thread, and so do its signals.
// Commands return a request number that comes back in commandDone.
class CoreClient : public QObject
{
    Q_OBJECT
public:
    // Null if the engine could not start.
    static std::unique_ptr<CoreClient> demo(int conversations, int messages);
    ~CoreClient() override;

    QStringList accounts() const;
    // Newest first.
    QList<ConversationRow> conversations(const QString &account) const;
    // Oldest first. A conversation key is "d:<id>" for a person and "g:<id>" for a group.
    QList<MessageRow> messageWindow(const QString &account, const QString &conversationKey) const;

    quint64 openConversation(const QString &account, const QString &conversationKey);
    quint64 loadOlder(const QString &account, const QString &conversationKey);
    quint64 loadNewer(const QString &account, const QString &conversationKey);

    enum class TestHook { Panic, KeepMarking, OutliveClient };
    // Does nothing useful unless built with test hooks.
    quint64 runTestHook(TestHook hook);

signals:
    void accountsChanged();
    void conversationsChanged(const QString &account);
    void messagesChanged(const QString &account, const QString &conversationKey);
    void commandDone(quint64 request, int errorCode); // 0 is success

private:
    CoreClient();
    void deliverChanges();

    struct Private;
    std::unique_ptr<Private> d;
};
