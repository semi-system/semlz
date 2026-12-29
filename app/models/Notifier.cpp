#include "Notifier.h"

#include "ContentText.h"
#include "Language.h"
#include "Names.h"

#include <QDateTime>

#include <algorithm>
#include <utility>

using namespace Qt::StringLiterals;

Notifier::Notifier(CoreClient *core, QObject *parent) : QObject(parent), m_core(core)
{
    // Several messages in one moment make one notification.
    m_together.setSingleShot(true);
    m_together.setInterval(400);
    connect(&m_together, &QTimer::timeout, this, &Notifier::tell);
    // News are worth more than a picture.
    m_patience.setSingleShot(true);
    m_patience.setInterval(1500);
    connect(&m_patience, &QTimer::timeout, this, [this] {
        m_core->cancel(m_ready.request);
        send({});
    });
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_ready.request && request != 0)
            send(errorCode ? QImage() : m_core->takePicture(request));
    });
    connect(core, &CoreClient::conversationsChanged, this, &Notifier::look);
    for (const AccountRow &account : core->accounts())
        look(account.id);
}

void Notifier::setInSight(const QString &account, const QString &conversationKey)
{
    m_account = account;
    m_key = conversationKey;
}

void Notifier::look(const QString &account)
{
    const bool first = !m_known.contains(account);
    const qint64 now = QDateTime::currentMSecsSinceEpoch();
    QHash<QString, Known> known = m_known.value(account);
    for (const ConversationRow &row : m_core->conversations(account)) {
        const Known before = known.value(row.key);
        known.insert(row.key, {row.unread, row.timestamp, row.mutedUntil, row.hidden});
        // What was there before the application started is not news.
        if (first || row.unread <= before.unread || row.previewOutgoing || row.mutedUntil > now)
            continue;
        if (account == m_account && row.key == m_key)
            continue;
        m_news.removeIf([&](const News &news) { return news.account == account && news.row.key == row.key; });
        m_news.append({account, row});
        if (!m_together.isActive())
            m_together.start();
    }
    m_known.insert(account, known);
    emit unreadChanged();
}

void Notifier::tell()
{
    const QList<News> news = std::exchange(m_news, {});
    if (news.isEmpty())
        return;
    if (m_ready.request) // Its picture takes too long.
        send({});
    const News &latest = *std::ranges::max_element(news, {}, [](const News &one) { return one.row.timestamp; });
    const ConversationRow &row = latest.row;
    if (row.hidden) {
        emit arrived(latest.account, row.key, {}, words(u"news.hidden"_s), int(news.size()) - 1, {});
        return;
    }
    const QString text = row.previewRecalled ? words(u"content.recalled"_s) : contentText(row.previewKind, row.preview).simplified();
    const bool group = row.key.startsWith(u"g:") && !row.previewSender.isEmpty();
    m_ready = {latest.account, row.key, nameText(row.title), group ? row.previewSender + u": "_s + text : text, int(news.size()) - 1};
    if (row.avatar.isEmpty())
        return send({});
    constexpr int side = 256; // As large as a system may want it.
    m_ready.request = m_core->loadPicture(latest.account, row.avatar, {.size = {side, side}, .fill = true, .radius = side});
    m_patience.start();
}

void Notifier::send(const QImage &face)
{
    m_patience.stop();
    const Ready ready = std::exchange(m_ready, {});
    emit arrived(ready.account, ready.key, ready.title, ready.text, ready.others, face.isNull() ? Names::face(ready.title, 256) : face);
}

int Notifier::unread() const
{
    int sum = 0;
    const qint64 now = QDateTime::currentMSecsSinceEpoch();
    for (const auto &conversations : m_known) {
        for (const Known &conversation : conversations)
            sum += conversation.hidden || conversation.mutedUntil > now ? 0 : int(conversation.unread);
    }
    return sum;
}
