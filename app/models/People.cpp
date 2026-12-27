#include "People.h"

#include "PictureProvider.h"

using namespace Qt::StringLiterals;

void People::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!core())
        return;
    connect(messages, &MessageModel::accountChanged, this, [this] {
        close();
        m_received.clear();
        m_sent.clear();
        m_known = false;
        emit requestsChanged();
        loadRequests();
    });
    connect(core(), &CoreClient::contactsChanged, this, [this](const QString &account) {
        if (m_messages && account == m_messages->account())
            loadRequests();
    });
    // Nothing can be asked while there is no connection.
    connect(core(), &CoreClient::accountsChanged, this, [this] {
        if (!m_known && !m_requests)
            loadRequests();
    });
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_requests) {
            m_requests = 0;
            if (errorCode)
                return;
            m_known = true;
            m_received.clear();
            m_sent.clear();
            for (const Person &person : core()->takeFriendRequests(request))
                (person.received ? m_received : m_sent).append(toMap(person));
            emit requestsChanged();
            update();
        } else if (request == m_looking) {
            m_looking = 0;
            m_found = errorCode ? Person() : core()->takePerson(request);
            update();
            emit personChanged();
            if (errorCode)
                emit lookingFailed();
            else if (m_found.id.isEmpty())
                emit nobodyFound();
        } else if (const auto deed = m_deeds.constFind(request); deed != m_deeds.constEnd()) {
            const auto [what, id] = *deed;
            m_deeds.erase(deed);
            emit busyChanged();
            errorCode ? emit failed(what) : emit done(what);
            // What is on the card has changed.
            if (!errorCode && id == m_found.id)
                look(core()->loadPerson(m_messages->account(), id));
        }
    });
    loadRequests();
}

void People::loadRequests()
{
    if (core() && !m_messages->account().isEmpty())
        m_requests = core()->loadFriendRequests(m_messages->account());
}

void People::look(quint64 request)
{
    m_looking = request;
    emit personChanged();
}

bool People::isPhone(const QString &text)
{
    int digits = 0;
    for (const QChar letter : text) {
        if (letter.isDigit())
            ++digits;
        else if (!u"+-.() "_s.contains(letter))
            return false;
    }
    return digits >= 9 && digits <= 15;
}

void People::find(const QString &phone)
{
    if (!core() || !isPhone(phone))
        return;
    m_found = {};
    update();
    look(core()->findPerson(m_messages->account(), phone));
}

void People::show(const QString &id)
{
    if (!core() || id.isEmpty())
        return;
    m_found = {};
    update();
    look(core()->loadPerson(m_messages->account(), id));
}

void People::close()
{
    m_looking = 0;
    m_found = {};
    update();
    emit personChanged();
}

void People::act(const QString &id, Deed deed, const QString &words)
{
    if (!core() || id.isEmpty())
        return;
    m_deeds.insert(core()->befriend(m_messages->account(), id, CoreClient::FriendDeed(deed), words), {deed, id});
    emit busyChanged();
}

QVariantMap People::toMap(const Person &person) const
{
    return {{u"id"_s, person.id},
            {u"key"_s, u"d:"_s + person.id},
            {u"name"_s, person.name},
            {u"ownName"_s, person.ownName},
            {u"avatar"_s, PictureProvider::source(m_messages->account(), person.avatar)},
            {u"about"_s, person.about},
            {u"birthday"_s, person.birthday},
            {u"isFriend"_s, person.isFriend},
            {u"isBlocked"_s, person.isBlocked},
            {u"words"_s, person.words}};
}

void People::update()
{
    QVariantMap next;
    if (!m_found.id.isEmpty()) {
        next = toMap(m_found);
        // Only the lists of requests tell who has asked whom.
        const auto in = [&](const QVariantList &list) {
            const auto one = std::ranges::find_if(list, [&](const QVariant &entry) { return entry.toMap()[u"id"_s] == m_found.id; });
            return one == list.end() ? QVariantMap() : one->toMap();
        };
        const QVariantMap asking = in(m_received);
        next[u"asking"_s] = !asking.isEmpty() && !m_found.isFriend;
        next[u"words"_s] = asking.value(u"words"_s);
        next[u"asked"_s] = !in(m_sent).isEmpty() && !m_found.isFriend;
    }
    if (next == m_person)
        return;
    m_person = next;
    emit personChanged();
}
