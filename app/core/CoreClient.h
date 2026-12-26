#pragma once

#include <QByteArray>
#include <QList>
#include <QObject>

#include <memory>

struct AccountRow
{
    enum Status { Connecting, Online, Offline, Expired, Unavailable };

    QString id;
    QString name;
    Status status = Connecting;
    quint32 unread = 0;
    bool complete = false; // whether no conversation is missing because it is still on its way

    bool operator==(const AccountRow &) const = default;
};

struct LoginStatus
{
    enum Step { Gone, Requesting, WaitingScan, WaitingConfirm, Authorized, Expired, Limited, Refused, Failed };

    Step step = Gone;
    QByteArray png;
    qint64 expiresAt = 0;
    QString name;
    quint32 retryAfter = 0; // seconds
    qint64 code = 0;        // the server's when refused, the engine's when failed
    QString account;        // who signed in, once authorized
    bool again = false;     // the code has changed and has to be scanned once more
};

struct ConversationRow
{
    QString key;
    QString title;
    QString preview;
    bool previewOutgoing = false;
    QString previewSender;
    bool previewRecalled = false;
    qint64 timestamp = 0;
    quint32 unread = 0;

    bool operator==(const ConversationRow &) const = default;
};

struct ContactRow
{
    QString key;
    QString name;

    bool operator==(const ContactRow &) const = default;
};

struct MessageRow
{
    enum State { Sending, Sent, Failed, Uncertain };

    qint64 localId = 0;
    QString senderId;
    QString senderName;
    QString body;
    qint64 timestamp = 0;
    bool outgoing = false;
    bool supported = true;
    State state = Sent;
    bool recalled = false; // then `body` is what it said, or empty if that is not known

    bool operator==(const MessageRow &) const = default;
};

// The interface's view of the Rust engine. Lives on the GUI thread, and so do its signals.
// Commands return a request number that comes back in commandDone.
class CoreClient : public QObject
{
    Q_OBJECT
public:
    // These are null if the engine could not start. Only one engine may use a folder at a time.
    static std::unique_ptr<CoreClient> open(const QString &dataFolder);
    // Connects to a server inside this process. Only in builds with test hooks.
    static std::unique_ptr<CoreClient> fake(const QString &dataFolder);
    static std::unique_ptr<CoreClient> demo(int conversations, int messages);
    ~CoreClient() override;

    QList<AccountRow> accounts() const;
    bool keysInFile() const;

    // Both return a number for the login. `renew` is an account to sign in again, or empty.
    quint64 startLogin(const QString &renew);
    quint64 startPasswordLogin(const QString &phone, const QString &password, const QString &renew);
    LoginStatus login(quint64 id) const;
    void cancelLogin(quint64 id);

    quint64 signOut(const QString &account);
    quint64 deleteData(const QString &account);
    // Tries again to open an account that was unavailable.
    quint64 reopen(const QString &account);

    // Newest first.
    QList<ConversationRow> conversations(const QString &account) const;
    // Everyone the account can write to, sorted by name.
    QList<ContactRow> contacts(const QString &account) const;
    // Oldest first. A conversation key is "d:<id>" for a person and "g:<id>" for a group.
    QList<MessageRow> messageWindow(const QString &account, const QString &conversationKey) const;

    quint64 openConversation(const QString &account, const QString &conversationKey);
    quint64 loadOlder(const QString &account, const QString &conversationKey);
    quint64 loadNewer(const QString &account, const QString &conversationKey);

    quint64 sendText(const QString &account, const QString &conversationKey, const QString &text);
    quint64 retrySend(const QString &account, qint64 localId);
    quint64 markRead(const QString &account, const QString &conversationKey);

    // See crates/im-bridge/src/fake.rs for what can be said.
    void tellFakeServer(const QString &action, const QString &argument = {});
    enum class TestHook { Panic, KeepMarking, OutliveClient };
    // Does nothing useful unless built with test hooks.
    quint64 runTestHook(TestHook hook);

signals:
    void accountsChanged();
    void loginChanged(quint64 id);
    void conversationsChanged(const QString &account);
    void contactsChanged(const QString &account);
    void messagesChanged(const QString &account, const QString &conversationKey);
    void commandDone(quint64 request, int errorCode); // 0 is success

private:
    CoreClient();
    void deliverChanges();
    template<typename Start>
    static std::unique_ptr<CoreClient> create(Start start);

    struct Private;
    std::unique_ptr<Private> d;
};
