#pragma once

#include "MessageModel.h"

#include <QTimer>
#include <QVariantList>

// Records a voice message for the conversation that is open, and sends it.
class VoiceRecorder : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // From the wish to record until it was sent or dropped.
    Q_PROPERTY(bool active READ active NOTIFY changed)
    Q_PROPERTY(QString time READ time NOTIFY changed)
    // How loud it was lately, from 0 to 1, the latest last.
    Q_PROPERTY(QVariantList levels READ levels NOTIFY changed)
    // As long as it can get.
    Q_PROPERTY(bool full READ full NOTIFY changed)

public:
    enum Trouble { NoMicrophone, TooShort, NotSent };
    Q_ENUM(Trouble)

    explicit VoiceRecorder(QObject *parent = nullptr);
    ~VoiceRecorder() override;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    bool active() const { return m_active; }
    QString time() const;
    QVariantList levels() const { return m_levels; }
    bool full() const { return m_state.full; }

    Q_INVOKABLE void start();
    Q_INVOKABLE void send();
    Q_INVOKABLE void cancel();

signals:
    void messagesChanged();
    void changed();
    void failed(Trouble trouble);

private:
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }
    void look();
    void end();

    QPointer<MessageModel> m_messages;
    RecorderState m_state;
    QVariantList m_levels;
    QTimer m_watch;
    quint64 m_opening = 0;
    quint64 m_sending = 0;
    bool m_active = false;
};
