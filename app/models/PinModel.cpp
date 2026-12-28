#include "PinModel.h"

#include "Faces.h"
#include "TimeText.h"

using namespace Qt::StringLiterals;

void PinModel::setMessages(MessageModel *messages)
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
    connect(core, &CoreClient::remindersChanged, this, [this](const QString &account) {
        if (m_messages && account == m_messages->account())
            load();
    });
    // While there is no connection nothing can be asked.
    connect(core, &CoreClient::accountsChanged, this, [this] {
        if (m_pins.isEmpty() && !m_request)
            load();
    });
    connect(core, &CoreClient::commandDone, this, [this, core](quint64 request, int errorCode) {
        // A change that ends after another conversation was opened says nothing about that one.
        if (request == m_request || (request == m_change && m_changed == m_messages->conversationKey())) {
            if (!errorCode)
                show(core->takePins(request));
        }
        if (request == m_request)
            m_request = 0;
        if (request == m_change) {
            m_change = 0;
            emit busyChanged();
            if (errorCode)
                emit failed();
        }
    });
    load();
}

void PinModel::load()
{
    if (!m_messages)
        return;
    const QString key = m_messages->conversationKey();
    m_request = key.isEmpty() ? 0 : m_messages->core()->loadPins(m_messages->account(), key);
}

void PinModel::show(const QList<PinRow> &pins)
{
    if (pins == m_pins)
        return;
    m_pins = pins;
    m_shown.clear();
    for (const PinRow &pin : pins)
        m_shown.append(QVariantMap{{u"id"_s, pin.id}, {u"what"_s, pin.isNote ? u"note"_s : pin.isPoll ? u"poll"_s : u"message"_s}, {u"name"_s, pin.message.senderName}, {u"text"_s, withFaces(pin.message.text.simplified())},
                                   {u"creator"_s, pin.creator}, {u"time"_s, pin.created ? listTime(pin.created, QDateTime::currentDateTime()) : QString()}});
    emit pinsChanged();
}

void PinModel::open(int place)
{
    if (!m_messages || place < 0 || place >= m_pins.size())
        return;
    if (m_pins[place].isNote || m_pins[place].isPoll)
        emit boardWanted();
    else
        m_messages->openOriginal(m_pins[place].message);
}

void PinModel::change(quint64 request)
{
    m_change = request;
    m_changed = m_messages->conversationKey();
    emit busyChanged();
}

void PinModel::pin(qint64 localId)
{
    if (!m_messages || m_change)
        return;
    const QString text = m_messages->quoted(localId)[u"text"_s].toString();
    change(m_messages->core()->pinMessage(m_messages->account(), m_messages->conversationKey(), localId, text));
}

void PinModel::pinItem(bool isPoll, const QString &item)
{
    if (m_messages && !m_change)
        change(m_messages->core()->pinItem(m_messages->account(), m_messages->conversationKey(), isPoll, item));
}

void PinModel::putFirst(const QString &id)
{
    if (m_messages && !m_change)
        change(m_messages->core()->pinFirst(m_messages->account(), m_messages->conversationKey(), id));
}

void PinModel::release(const QString &id)
{
    if (m_messages && !m_change)
        change(m_messages->core()->releasePin(m_messages->account(), m_messages->conversationKey(), id));
}
