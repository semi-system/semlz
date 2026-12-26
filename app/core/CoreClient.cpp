#include "CoreClient.h"

#include "UiWaker.h"
#include "im_bridge_cxx/lib.h"
#include "rust/cxx.h"

#include <QDebug>

#include <optional>

namespace ffi = im::ffi;

namespace {

QString toQt(const rust::String &text)
{
    return QString::fromUtf8(text.data(), qsizetype(text.size()));
}

// Keeps the UTF-8 bytes alive for the duration of a call.
class Utf8
{
public:
    explicit Utf8(const QString &text) : m_bytes(text.toUtf8()) {}
    operator rust::Str() const { return {m_bytes.constData(), size_t(m_bytes.size())}; }

private:
    QByteArray m_bytes;
};

MessageRow::State toQt(ffi::MessageState state)
{
    switch (state) {
    case ffi::MessageState::Sending:
        return MessageRow::Sending;
    case ffi::MessageState::Sent:
        return MessageRow::Sent;
    case ffi::MessageState::Failed:
        return MessageRow::Failed;
    case ffi::MessageState::Uncertain:
        return MessageRow::Uncertain;
    }
    Q_UNREACHABLE_RETURN(MessageRow::Uncertain);
}

} // namespace

struct CoreClient::Private
{
    std::shared_ptr<UiWaker::Target> wakeTarget;
    std::optional<rust::Box<ffi::Core>> core;
};

CoreClient::CoreClient() : d(std::make_unique<Private>())
{
    d->wakeTarget = std::make_shared<UiWaker::Target>(this, [this] { deliverChanges(); });
}

CoreClient::~CoreClient()
{
    d->wakeTarget->detach();
}

std::unique_ptr<CoreClient> CoreClient::demo(int conversations, int messages)
{
    std::unique_ptr<CoreClient> client(new CoreClient);
    try {
        client->d->core.emplace(ffi::new_demo_core(std::make_unique<UiWaker>(client->d->wakeTarget),
                                                   quint32(qMax(0, conversations)),
                                                   quint32(qMax(0, messages))));
    } catch (const rust::Error &error) {
        qCritical() << "Cannot start the engine:" << error.what();
        return nullptr;
    }
    return client;
}

QStringList CoreClient::accounts() const
{
    QStringList result;
    for (const rust::String &account : (*d->core)->accounts())
        result.append(toQt(account));
    return result;
}

QList<ConversationRow> CoreClient::conversations(const QString &account) const
{
    const auto items = (*d->core)->conversations(Utf8(account));
    QList<ConversationRow> rows;
    rows.reserve(qsizetype(items.size()));
    for (const ffi::ConversationItem &item : items) {
        rows.append({.key = toQt(item.key),
                     .title = toQt(item.title),
                     .preview = toQt(item.preview),
                     .timestamp = item.last_ts_ms,
                     .unread = item.unread});
    }
    return rows;
}

QList<MessageRow> CoreClient::messageWindow(const QString &account,
                                            const QString &conversationKey) const
{
    const auto items = (*d->core)->message_window(Utf8(account), Utf8(conversationKey));
    QList<MessageRow> rows;
    rows.reserve(qsizetype(items.size()));
    for (const ffi::MessageItem &item : items) {
        rows.append({.localId = item.local_id,
                     .senderName = toQt(item.sender_name),
                     .body = toQt(item.body),
                     .timestamp = item.ts_ms,
                     .outgoing = item.outgoing,
                     .supported = item.supported,
                     .state = toQt(item.state)});
    }
    return rows;
}

quint64 CoreClient::openConversation(const QString &account, const QString &conversationKey)
{
    return (*d->core)->open_conversation(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::loadOlder(const QString &account, const QString &conversationKey)
{
    return (*d->core)->load_older(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::loadNewer(const QString &account, const QString &conversationKey)
{
    return (*d->core)->load_newer(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::runTestHook(TestHook hook)
{
    switch (hook) {
    case TestHook::Panic:
        return (*d->core)->run_test_hook(ffi::TestHook::Panic);
    case TestHook::KeepMarking:
        return (*d->core)->run_test_hook(ffi::TestHook::KeepMarking);
    case TestHook::OutliveClient:
        return (*d->core)->run_test_hook(ffi::TestHook::OutliveClient);
    }
    Q_UNREACHABLE_RETURN(0);
}

void CoreClient::deliverChanges()
{
    for (const ffi::ChangeItem &change : (*d->core)->take_changes()) {
        switch (change.kind) {
        case ffi::ChangeKind::Accounts:
            emit accountsChanged();
            break;
        case ffi::ChangeKind::Conversations:
            emit conversationsChanged(toQt(change.account));
            break;
        case ffi::ChangeKind::Messages:
            emit messagesChanged(toQt(change.account), toQt(change.conversation));
            break;
        case ffi::ChangeKind::CommandDone:
            emit commandDone(change.request, change.error);
            break;
        }
    }
}
