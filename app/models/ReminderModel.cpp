#include "ReminderModel.h"

#include "Language.h"
#include "TimeText.h"

using namespace Qt::StringLiterals;

void ReminderModel::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    if (m_messages) {
        disconnect(m_messages, nullptr, this, nullptr);
        disconnect(m_messages->core(), nullptr, this, nullptr);
    }
    disconnect(&Language::instance(), nullptr, this, nullptr);
    connect(&Language::instance(), &Language::changed, this, &ReminderModel::load);
    m_messages = messages;
    emit messagesChanged();
    CoreClient *core = messages ? messages->core() : nullptr;
    if (!core)
        return;
    connect(messages, &MessageModel::conversationKeyChanged, this, &ReminderModel::load);
    connect(messages, &MessageModel::membersChanged, this, &ReminderModel::answersChanged);
    connect(core, &CoreClient::remindersChanged, this, [this](const QString &account) {
        if (m_messages && account == m_messages->account())
            load();
    });
    // While there is no connection nothing can be asked.
    connect(core, &CoreClient::accountsChanged, this, [this] {
        if (m_coming.isEmpty() && !m_request)
            load();
    });
    connect(core, &CoreClient::commandDone, this, [this, core](quint64 request, int errorCode) {
        if (const QString reminder = m_asked.take(request); !reminder.isEmpty() && !errorCode) {
            m_answers.insert(reminder, core->takeReminderAnswers(request));
            emit answersChanged();
        }
        if (request == m_request || request == m_change) {
            if (!errorCode)
                show(core->takeReminders(request));
        }
        if (request == m_request)
            m_request = 0;
        if (request == m_change) {
            m_change = 0;
            emit busyChanged();
            errorCode ? emit failed() : emit done();
        }
    });
    load();
}

void ReminderModel::load()
{
    if (!m_messages)
        return;
    if (sender() == m_messages) {
        m_asked.clear();
        m_answers.clear();
        show({});
        emit answersChanged();
    }
    const QString key = m_messages->conversationKey();
    m_request = key.isEmpty() ? 0 : m_messages->core()->loadReminders(m_messages->account(), key);
}

void ReminderModel::show(const QList<ReminderRow> &reminders)
{
    static const QStringList repeats{QString(), u"reminder.daily"_s, u"reminder.weekly"_s, u"reminder.monthly"_s};
    const qint64 now = QDateTime::currentMSecsSinceEpoch();
    QVariantList coming;
    for (const ReminderRow &reminder : reminders) {
        if (reminder.start < now && !reminder.repeat)
            continue;
        coming.append(QVariantMap{{u"id"_s, reminder.id},
                                  {u"title"_s, reminder.title},
                                  {u"repeat"_s, reminder.repeat ? words(repeats.value(reminder.repeat)) : QString()},
                                  {u"moment"_s, momentParts(reminder.start)},
                                  {u"start"_s, reminder.start},
                                  {u"kind"_s, reminder.repeat},
                                  {u"yes"_s, reminder.yes},
                                  {u"no"_s, reminder.no},
                                  {u"answer"_s, reminder.answer}});
    }
    if (coming == m_coming)
        return;
    m_coming = coming;
    emit comingChanged();
}

void ReminderModel::askAnswers(const QString &id)
{
    if (!m_messages || m_asked.values().contains(id))
        return;
    m_messages->loadMembers();
    m_asked.insert(m_messages->core()->loadReminderAnswers(m_messages->account(), id), id);
}

QVariantMap ReminderModel::answers() const
{
    if (!m_messages)
        return {};
    const QVariantList members = m_messages->members();
    const auto names = [&](const QStringList &ids) {
        QStringList names;
        int others = 0;
        for (const QString &id : ids) {
            QString name = m_contacts ? m_contacts->nameOf(u"d:"_s + id) : QString();
            const auto member = std::ranges::find_if(members, [&](const QVariant &one) { return one.toMap()[u"id"_s] == id; });
            if (name.isEmpty() && member != members.end())
                name = member->toMap()[u"name"_s].toString();
            if (name.isEmpty())
                ++others;
            else
                names.append(name);
        }
        if (others && !names.isEmpty())
            names.append(words(u"poll.others"_s, {{u"count"_s, others}}));
        return names.join(u", "_s);
    };
    QVariantMap answers;
    for (const auto &[reminder, said] : m_answers.asKeyValueRange())
        answers.insert(reminder, QVariantMap{{u"yes"_s, names(said.first)}, {u"no"_s, names(said.second)}});
    return answers;
}

qint64 ReminderModel::timeOf(const QString &day, const QString &time)
{
    // Zeros in front may be left out.
    const QString format = words(u"time.format.entry"_s).replace(u"dd"_s, u"d"_s).replace(u"MM"_s, u"M"_s);
    const QDate date = QDate::fromString(day.trimmed(), format);
    const QTime clock = QTime::fromString(time.trimmed(), u"H:m"_s);
    if (!date.isValid() || !clock.isValid())
        return 0;
    const qint64 moment = QDateTime(date, clock).toMSecsSinceEpoch();
    return moment > QDateTime::currentMSecsSinceEpoch() ? moment : 0;
}

QString ReminderModel::inWords(qint64 time)
{
    return momentText(time, QDateTime::currentDateTime());
}

QString ReminderModel::dayOf(qint64 time)
{
    return QDateTime::fromMSecsSinceEpoch(time).toString(words(u"time.format.entry"_s));
}

qint64 ReminderModel::soon()
{
    constexpr qint64 hour = 3600 * 1000;
    return (QDateTime::currentMSecsSinceEpoch() / hour + 1) * hour;
}

void ReminderModel::wait(quint64 request)
{
    m_change = request;
    emit busyChanged();
}

void ReminderModel::create(const QString &title, qint64 time, Repeat repeat)
{
    if (m_messages && !m_change && !title.trimmed().isEmpty())
        wait(m_messages->core()->createReminder(m_messages->account(), m_messages->conversationKey(), title.trimmed(), time, repeat));
}

void ReminderModel::change(const QString &id, const QString &title, qint64 time, Repeat repeat)
{
    if (m_messages && !m_change && !title.trimmed().isEmpty())
        wait(m_messages->core()->changeReminder(m_messages->account(), m_messages->conversationKey(), id, title.trimmed(), time, repeat));
}

void ReminderModel::answer(const QString &id, bool comes)
{
    if (m_messages && !m_change)
        wait(m_messages->core()->answerReminder(m_messages->account(), m_messages->conversationKey(), id, comes));
}

void ReminderModel::remove(const QString &id)
{
    if (m_messages && !m_change)
        wait(m_messages->core()->removeReminder(m_messages->account(), m_messages->conversationKey(), id));
}
