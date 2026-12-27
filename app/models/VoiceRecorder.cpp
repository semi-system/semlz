#include "VoiceRecorder.h"

#include "ContentText.h"

#include <cmath>

static constexpr quint32 ShortestMs = 700;
static constexpr qsizetype MostLevels = 48;

VoiceRecorder::VoiceRecorder(QObject *parent) : QObject(parent)
{
    // Only while something is recorded.
    m_watch.setInterval(80);
    connect(&m_watch, &QTimer::timeout, this, &VoiceRecorder::look);
}

VoiceRecorder::~VoiceRecorder()
{
    if (m_active)
        cancel();
}

void VoiceRecorder::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!core())
        return;
    // What was said to one person must not reach another.
    connect(messages, &MessageModel::conversationKeyChanged, this, &VoiceRecorder::cancel);
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_opening) {
            m_opening = 0;
            if (errorCode) {
                end();
                emit failed(NoMicrophone);
            } else if (m_active) {
                m_watch.start();
            } else {
                core()->cancelRecording(); // Dropped before the microphone was open.
            }
        } else if (request == m_sending) {
            m_sending = 0;
            if (errorCode)
                emit failed(NotSent);
        }
    });
}

QString VoiceRecorder::time() const
{
    return durationText(m_state.duration / 1000 * 1000); // Only whole seconds that have passed.
}

void VoiceRecorder::start()
{
    if (m_active || m_opening || !core())
        return;
    m_active = true;
    m_opening = core()->startRecording();
    emit changed();
}

void VoiceRecorder::look()
{
    m_state = core()->recordingState();
    // Quiet speech is seen as well.
    m_levels.append(std::sqrt(m_state.level / 255.0));
    if (m_levels.size() > MostLevels)
        m_levels.removeFirst();
    emit changed();
}

void VoiceRecorder::send()
{
    if (!m_active || m_opening || !core())
        return;
    if (core()->recordingState().duration < ShortestMs) {
        cancel();
        emit failed(TooShort);
        return;
    }
    m_sending = core()->sendRecording(m_messages->account(), m_messages->conversationKey());
    end();
}

void VoiceRecorder::cancel()
{
    if (!m_active)
        return;
    if (core() && !m_opening)
        core()->cancelRecording();
    end();
}

void VoiceRecorder::end()
{
    m_active = false;
    m_watch.stop();
    m_state = {};
    m_levels.clear();
    emit changed();
}
