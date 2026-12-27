#include "QuickMessages.h"

#include "Names.h"

using namespace Qt::StringLiterals;

void QuickMessages::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!core())
        return;
    connect(messages, &MessageModel::accountChanged, this, [this] {
        m_known = false;
        m_request = 0;
        m_all.clear();
        emit allChanged();
        if (std::exchange(m_change, 0))
            emit busyChanged();
    });
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        const bool changed = request == m_change;
        if (!changed && request != m_request)
            return;
        (changed ? m_change : m_request) = 0;
        if (!errorCode) {
            m_known = true;
            m_all.clear();
            for (const QuickMessage &message : core()->takeQuickMessages(request))
                m_all.append(QVariantMap{{u"id"_s, message.id}, {u"keyword"_s, message.keyword}, {u"text"_s, message.text}});
            emit allChanged();
        }
        if (!changed)
            return;
        emit busyChanged();
        errorCode ? emit failed() : emit saved();
    });
}

void QuickMessages::load()
{
    if (core() && !m_known && !m_request)
        m_request = core()->loadQuickMessages(m_messages->account());
}

QVariantList QuickMessages::matching(const QString &beginning) const
{
    const QString wanted = Names::plain(beginning);
    QVariantList found;
    for (const QVariant &entry : m_all) {
        const QVariantMap message = entry.toMap();
        if (Names::plain(message[u"keyword"_s].toString()).startsWith(wanted))
            found.append(message);
    }
    return found;
}

void QuickMessages::save(qint64 id, const QString &keyword, const QString &text)
{
    if (core() && !busy())
        change(core()->saveQuickMessage(m_messages->account(), {.id = id, .keyword = keyword, .text = text}));
}

void QuickMessages::remove(qint64 id)
{
    if (core() && !busy())
        change(core()->removeQuickMessage(m_messages->account(), id));
}

void QuickMessages::change(quint64 request)
{
    m_change = request;
    emit busyChanged();
}
