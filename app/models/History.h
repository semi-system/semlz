#pragma once

#include "MessageModel.h"

// Brings in what was written before, from the phone.
class History : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    Q_PROPERTY(Step step READ step NOTIFY changed)
    // Of conversations, from 0 to 1.
    Q_PROPERTY(qreal progress READ progress NOTIFY changed)
    // Somebody has agreed, and the phone gets everything together before any of it comes.
    Q_PROPERTY(bool packing READ packing NOTIFY changed)
    // So many messages have arrived.
    Q_PROPERTY(int arrived READ arrived NOTIFY changed)
    // How the last one ended.
    Q_PROPERTY(Result result READ result NOTIFY changed)

public:
    enum Step { Idle, Calling, Asking, Receiving };
    Q_ENUM(Step)
    enum Result { None, Done, Declined, NoAnswer, NotNow, Failed };
    Q_ENUM(Result)

    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    Step step() const { return Step(m_state.step); }
    qreal progress() const { return m_state.all ? qreal(m_state.done) / m_state.all : 0; }
    bool packing() const { return step() == Receiving && m_state.all == 0; }
    int arrived() const { return m_state.messages; }
    Result result() const { return m_result; }

    // Everything if `days` is 0.
    Q_INVOKABLE void bring(int days);
    Q_INVOKABLE void stop();

signals:
    void messagesChanged();
    void changed();

private:
    void look();

    QPointer<MessageModel> m_messages;
    HistoryState m_state;
    Result m_result = None;
    bool m_stopped = false;
    quint64 m_request = 0;
};
