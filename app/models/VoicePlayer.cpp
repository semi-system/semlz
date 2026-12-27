#include "VoicePlayer.h"

#include "ContentText.h"

VoicePlayer::VoicePlayer(QObject *parent) : QObject(parent)
{
    // Only while something plays.
    m_watch.setInterval(100);
    connect(&m_watch, &QTimer::timeout, this, &VoicePlayer::look);
}

VoicePlayer::~VoicePlayer()
{
    if (CoreClient *core = m_messages ? m_messages->core() : nullptr)
        core->stopVoice();
}

void VoicePlayer::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    CoreClient *core = messages ? messages->core() : nullptr;
    if (!core)
        return;
    connect(messages, &MessageModel::conversationKeyChanged, this, &VoicePlayer::forget);
    connect(core, &CoreClient::commandDone, this, [this, core](quint64 request, int errorCode) {
        if (request == m_request) {
            m_request = 0;
            if (errorCode) {
                m_current.clear();
                emit failed(errorCode == CoreClient::UnavailableError ? NoLoudspeaker : CannotPlay);
            } else {
                QVariantList peaks;
                for (const char peak : core->takePeaks(request))
                    peaks.append(quint8(peak) / 255.0);
                m_peaks.insert(m_current, peaks);
                ++m_revision;
                emit revisionChanged();
                m_watch.start();
            }
            look();
        } else if (m_reading.remove(request)) {
            ++m_revision;
            emit revisionChanged();
            if (errorCode)
                emit failed(errorCode == CoreClient::NotFoundError ? NoWords : CannotRead);
        }
    });
}

void VoicePlayer::look()
{
    if (!m_messages || !m_messages->core())
        return;
    m_state = m_messages->core()->voiceState();
    if (!m_state.playing)
        m_watch.stop();
    emit changed();
}

void VoicePlayer::forget()
{
    if (m_current.isEmpty())
        return;
    m_messages->core()->stopVoice();
    m_request = 0;
    m_current.clear();
    look();
}

double VoicePlayer::place() const
{
    // One that has been heard to the end is ready to be heard again.
    const bool atEnd = !m_state.playing && m_state.position >= m_state.duration;
    return m_state.duration && !atEnd ? double(m_state.position) / m_state.duration : 0;
}

QString VoicePlayer::time() const
{
    return durationText(m_state.position);
}

void VoicePlayer::toggle(const QString &url)
{
    if (!m_messages || !m_messages->core() || (m_request && url == m_current))
        return;
    if (url == m_current && m_state.playing) {
        m_messages->core()->pauseVoice();
        look();
        return;
    }
    m_current = url;
    m_request = m_messages->core()->playVoice(m_messages->account(), url);
    emit changed();
}

void VoicePlayer::seek(double place)
{
    if (!m_messages || !m_messages->core() || m_current.isEmpty() || !m_state.duration)
        return;
    m_messages->core()->seekVoice(quint32(qBound(0.0, place, 1.0) * m_state.duration));
    look();
}

void VoicePlayer::read(qint64 localId)
{
    if (!m_messages || !m_messages->core() || isBeingRead(localId))
        return;
    m_reading.insert(m_messages->core()->readVoice(m_messages->account(), localId), localId);
    ++m_revision;
    emit revisionChanged();
}
