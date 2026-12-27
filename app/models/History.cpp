#include "History.h"

#include <QDateTime>

void History::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    CoreClient *core = messages ? messages->core() : nullptr;
    if (!core)
        return;
    connect(messages, &MessageModel::accountChanged, this, [this] {
        m_request = 0;
        m_result = None;
        look();
    });
    // Also one that was started before this page was opened.
    connect(core, &CoreClient::progressed, this, &History::look);
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        m_request = 0;
        // The last steps may have gone by unseen.
        const int arrived = errorCode ? m_state.messages : int(m_messages->core()->takeSize(request));
        m_result = m_stopped                                     ? None
                   : !errorCode                                  ? Done
                   : errorCode == CoreClient::RejectedError      ? Declined
                   : errorCode == CoreClient::TimeoutError       ? NoAnswer
                   : errorCode == CoreClient::UnavailableError   ? NotNow
                                                                 : Failed;
        look();
        m_state.messages = arrived;
        emit changed();
    });
    look();
}

void History::look()
{
    const HistoryState now = m_messages && m_messages->core() ? m_messages->core()->historyState(m_messages->account()) : HistoryState();
    // The number stays to be seen when it is over.
    const int arrived = now.step == HistoryState::Idle ? m_state.messages : now.messages;
    m_state = now;
    m_state.messages = arrived;
    emit changed();
}

void History::bring(int days)
{
    if (!m_messages || !m_messages->core() || step() != Idle)
        return;
    m_result = None;
    m_stopped = false;
    m_state.messages = 0;
    const qint64 from = days ? QDateTime::currentDateTime().addDays(-days).toMSecsSinceEpoch() : 0;
    m_request = m_messages->core()->bringHistory(m_messages->account(), from);
    look();
}

void History::stop()
{
    if (!m_messages || !m_messages->core())
        return;
    m_stopped = true;
    m_messages->core()->cancelHistory(m_messages->account());
}
