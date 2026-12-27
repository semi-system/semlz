#pragma once

#include "MessageModel.h"

#include <QHash>
#include <QSet>
#include <QTimer>
#include <QVariantList>

// Plays voice messages, one at a time, and has them turned into text.
class VoicePlayer : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // The address of the one that was started last, or empty.
    Q_PROPERTY(QString current READ current NOTIFY changed)
    // It is on its way.
    Q_PROPERTY(bool loading READ loading NOTIFY changed)
    Q_PROPERTY(bool playing READ playing NOTIFY changed)
    // From 0 to 1.
    Q_PROPERTY(double place READ place NOTIFY changed)
    Q_PROPERTY(QString time READ time NOTIFY changed)
    // Changes when `peaksOf` or `isBeingRead` may say something else.
    Q_PROPERTY(int revision READ revision NOTIFY revisionChanged)

public:
    enum Trouble { CannotPlay, NoLoudspeaker, CannotRead, NoWords };
    Q_ENUM(Trouble)

    explicit VoicePlayer(QObject *parent = nullptr);
    ~VoicePlayer() override;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QString current() const { return m_current; }
    bool loading() const { return m_request != 0; }
    bool playing() const { return m_state.playing; }
    double place() const;
    QString time() const;
    int revision() const { return m_revision; }

    // Plays it, or pauses it if it is playing.
    Q_INVOKABLE void toggle(const QString &url);
    Q_INVOKABLE void stop() { forget(); }
    Q_INVOKABLE void seek(double place);
    // Numbers from 0 to 1. Empty until it was played once.
    Q_INVOKABLE QVariantList peaksOf(const QString &url) const { return m_peaks.value(url); }
    // Has the words appear in the message.
    Q_INVOKABLE void read(qint64 localId);
    Q_INVOKABLE bool isBeingRead(qint64 localId) const { return m_reading.values().contains(localId); }

signals:
    void messagesChanged();
    void changed();
    void revisionChanged();
    void failed(Trouble trouble);

private:
    void look();
    void forget();

    QPointer<MessageModel> m_messages;
    QString m_current;
    VoiceState m_state;
    QTimer m_watch;
    quint64 m_request = 0;
    QHash<QString, QVariantList> m_peaks;
    QHash<quint64, qint64> m_reading;
    int m_revision = 0;
};
