#include "LaterModel.h"

#include "Language.h"
#include "TimeText.h"

using namespace Qt::StringLiterals;

void LaterModel::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    if (m_messages) {
        disconnect(m_messages, nullptr, this, nullptr);
        disconnect(m_messages->core(), nullptr, this, nullptr);
    }
    m_messages = messages;
    emit messagesChanged();
    CoreClient *core = messages ? messages->core() : nullptr;
    if (!core)
        return;
    connect(messages, &MessageModel::conversationKeyChanged, this, [this] {
        show({});
        load();
    });
    connect(core, &CoreClient::commandDone, this, [this, core](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        m_request = 0;
        if (!errorCode)
            show(core->takeLater(request));
    });
    connect(core, &CoreClient::laterChanged, this, [this](const QString &account) {
        if (m_messages && account == m_messages->account())
            load();
    });
    connect(&Language::instance(), &Language::changed, this, &LaterModel::load);
    load();
}

void LaterModel::load()
{
    if (!m_messages)
        return;
    const QString key = m_messages->conversationKey();
    m_request = key.isEmpty() ? 0 : m_messages->core()->loadLater(m_messages->account(), key);
}

void LaterModel::show(const QList<LaterRow> &later)
{
    QVariantList waiting;
    int missed = 0;
    for (const LaterRow &one : later) {
        waiting.append(QVariantMap{{u"id"_s, one.id},
                                   {u"text"_s, one.text.simplified()},
                                   {u"when"_s, momentParts(one.due)[u"when"_s]},
                                   {u"missed"_s, one.missed}});
        missed += one.missed;
    }
    if (waiting == m_waiting)
        return;
    m_waiting = waiting;
    m_missed = missed;
    emit waitingChanged();
}

void LaterModel::sendNow(qint64 id)
{
    if (m_messages)
        m_messages->core()->sendLaterNow(m_messages->account(), id);
}

void LaterModel::remove(qint64 id)
{
    if (m_messages)
        m_messages->core()->removeLater(m_messages->account(), id);
}
