#include "Presence.h"

#include "Language.h"

#include <QDateTime>

using namespace Qt::StringLiterals;

// The service tells it for all friends at once, so asking for one costs as much.
static constexpr int EveryMs = 2 * 60 * 1000;
// Somebody who is here is only heard of every few minutes.
static constexpr qint64 HereMinutes = 5;

Presence::Presence(QObject *parent) : QObject(parent)
{
    m_again.setInterval(EveryMs);
    connect(&m_again, &QTimer::timeout, this, &Presence::ask);
}

void Presence::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!messages || !messages->core())
        return;
    connect(messages, &MessageModel::accountChanged, this, [this] {
        forget();
        ask();
    });
    // Nothing can be asked before there is a connection.
    connect(messages->core(), &CoreClient::accountsChanged, this, [this] {
        if (m_seen.isEmpty())
            ask();
    });
    connect(messages->core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        m_request = 0;
        if (!errorCode)
            m_seen = m_messages->core()->takePresence(request);
        changed(); // Time has passed in any case.
    });
    ask();
}

void Presence::setActive(bool active)
{
    if (active == m_active)
        return;
    m_active = active;
    emit activeChanged();
    if (active) {
        m_again.start();
        ask();
    } else {
        m_again.stop();
        forget();
    }
}

void Presence::ask()
{
    if (m_active && !m_request && m_messages && m_messages->core() && !m_messages->account().isEmpty())
        m_request = m_messages->core()->loadPresence(m_messages->account());
}

void Presence::forget()
{
    m_request = 0;
    m_seen.clear();
    changed();
}

void Presence::changed()
{
    ++m_revision;
    emit updated();
}

qint64 Presence::minutesSince(const QString &conversationKey) const
{
    const qint64 seen = conversationKey.startsWith(u"d:") ? m_seen.value(conversationKey.sliced(2)) : 0;
    return seen > 0 ? std::max<qint64>(0, (QDateTime::currentMSecsSinceEpoch() - seen) / 60'000) : -1;
}

bool Presence::isHere(const QString &conversationKey) const
{
    const qint64 minutes = minutesSince(conversationKey);
    return minutes >= 0 && minutes < HereMinutes;
}

QString Presence::text(const QString &conversationKey) const
{
    const qint64 minutes = minutesSince(conversationKey);
    if (minutes < 0 || minutes >= 7 * 24 * 60)
        return {}; // So long ago that it says nothing.
    if (minutes < HereMinutes)
        return words(u"presence.here"_s);
    if (minutes < 60)
        return words(u"presence.minutes"_s, {{u"count"_s, minutes}});
    if (minutes < 24 * 60)
        return words(u"presence.hours"_s, {{u"count"_s, minutes / 60}});
    return words(u"presence.days"_s, {{u"count"_s, minutes / (24 * 60)}});
}
