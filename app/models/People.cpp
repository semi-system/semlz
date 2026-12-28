#include "People.h"

#include "Language.h"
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
        m_suggested.clear();
        m_known = false;
        emit requestsChanged();
        m_invitations.clear();
        m_blocked.clear();
        m_blockedRequest = 0;
        m_blockedKnown = false;
        emit blockedChanged();
        m_refused.clear();
        m_hereRequest = {};
        emit blockedHereChanged();
        loadRequests();
    });
    connect(messages, &MessageModel::conversationKeyChanged, this, [this] {
        emit blockedHereChanged();
        askHere();
    });
    connect(core(), &CoreClient::contactsChanged, this, [this](const QString &account) {
        if (m_messages && account == m_messages->account()) {
            loadRequests();
            askHere();
        }
    });
    // Nothing can be asked while there is no connection.
    connect(core(), &CoreClient::accountsChanged, this, [this] {
        if (!m_known && !m_requests) {
            loadRequests();
            askHere();
        }
    });
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_hereRequest.first) {
            const QString id = std::exchange(m_hereRequest, {}).second;
            if (errorCode)
                return;
            const Person person = core()->takePerson(request);
            if (person.isOfficial)
                m_officials.insert(id);
            refuse(id, person.isBlocked);
        } else if (request == m_requests) {
            m_requests = 0;
            if (errorCode)
                return;
            m_known = true;
            m_received.clear();
            m_sent.clear();
            m_suggested.clear();
            for (const Person &person : core()->takeFriendRequests(request))
                (person.received ? m_received : person.suggestion.isEmpty() ? m_sent : m_suggested).append(toMap(person));
            emit requestsChanged();
            update();
        } else if (request == m_invitationsRequest) {
            m_invitationsRequest = 0;
            if (errorCode)
                return;
            m_invitations.clear();
            for (const Invitation &one : core()->takeInvitations(request))
                m_invitations.append(QVariantMap{{u"id"_s, one.group},
                                                 {u"name"_s, one.name},
                                                 {u"avatar"_s, PictureProvider::source(m_messages->account(), one.avatar)},
                                                 {u"by"_s, one.by},
                                                 {u"waits"_s, one.waits}});
            emit requestsChanged();
        } else if (request == m_answering) {
            m_answering = 0;
            emit busyChanged();
            // Having to wait is told by the list itself.
            constexpr int Waiting = 11; // As in ErrorCode of the engine.
            if (errorCode && errorCode != Waiting)
                emit invitationFailed();
            loadInvitations();
        } else if (request == m_blockedRequest) {
            m_blockedRequest = 0;
            if (errorCode)
                return;
            m_blocked.clear();
            for (const ContactRow &person : core()->takeMembers(request))
                m_blocked.append(QVariantMap{{u"id"_s, person.key.sliced(2)},
                                             {u"name"_s, person.name},
                                             {u"avatar"_s, PictureProvider::source(m_messages->account(), person.avatar)}});
            m_blockedKnown = true;
            emit blockedChanged();
        } else if (request == m_looking) {
            m_looking = 0;
            m_found = errorCode ? Person() : core()->takePerson(request);
            update();
            emit personChanged();
            if (errorCode)
                emit lookingFailed();
            else if (m_found.id.isEmpty())
                emit nobodyFound();
        } else if (m_cards.remove(request)) {
            if (errorCode)
                emit sharingFailed();
            else if (m_cards.isEmpty())
                emit shared();
        } else if (const auto deed = m_deeds.constFind(request); deed != m_deeds.constEnd()) {
            const auto [what, id] = *deed;
            m_deeds.erase(deed);
            emit busyChanged();
            if (!errorCode && (what == Block || what == Unblock))
                refuse(id, what == Block);
            errorCode ? emit failed(what) : emit done(what);
            if (!errorCode && m_blockedKnown && (what == Block || what == Unblock))
                loadBlocked();
            // What is on the card has changed.
            if (!errorCode && id == m_found.id)
                look(core()->loadPerson(m_messages->account(), id));
        }
    });
    loadRequests();
    askHere();
}

QString People::here() const
{
    const QString key = m_messages ? m_messages->conversationKey() : QString();
    return key.startsWith(u"d:") ? key.sliced(2) : QString();
}

void People::askHere()
{
    if (core() && !m_messages->account().isEmpty() && !here().isEmpty())
        m_hereRequest = {core()->loadProfile(m_messages->account(), here()), here()};
}

void People::refuse(const QString &id, bool refused)
{
    if (refused == m_refused.contains(id))
        return;
    refused ? (void)m_refused.insert(id) : (void)m_refused.remove(id);
    emit blockedHereChanged();
}

void People::loadRequests()
{
    if (core() && !m_messages->account().isEmpty())
        m_requests = core()->loadFriendRequests(m_messages->account());
    loadInvitations();
}

void People::loadInvitations()
{
    if (core() && !m_messages->account().isEmpty())
        m_invitationsRequest = core()->loadInvitations(m_messages->account());
}

void People::answerInvitation(const QString &group, bool yes)
{
    if (!core() || m_answering)
        return;
    m_answering = core()->answerInvitation(m_messages->account(), group, yes);
    emit busyChanged();
}

void People::loadBlocked()
{
    if (core() && !m_messages->account().isEmpty())
        m_blockedRequest = core()->loadBlocked(m_messages->account());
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
    using Asked = CoreClient::FriendDeed;
    Asked asked = deed == Dismiss ? Asked::Dismiss : Asked(deed);
    if (m_officials.contains(id) || (m_found.id == id && m_found.isOfficial))
        asked = deed == Block ? Asked::BlockOfficial : deed == Unblock ? Asked::UnblockOfficial : asked;
    m_deeds.insert(core()->befriend(m_messages->account(), id, asked, words), {deed, id});
    emit busyChanged();
}

void People::share(const QString &id, const QStringList &conversationKeys)
{
    if (!core())
        return;
    for (const QString &key : conversationKeys)
        m_cards.insert(core()->sendContact(m_messages->account(), key, id));
}

QString People::phoneText(const QString &phone)
{
    if (!phone.startsWith(u"84") || phone.size() != 11)
        return phone;
    return u"+84 "_s + phone.sliced(2, 3) + u' ' + phone.sliced(5, 3) + u' ' + phone.sliced(8);
}

QVariantMap People::toMap(const Person &person) const
{
    QStringList groups;
    for (const QString &group : person.groups)
        groups.append(u"g:"_s + group);
    return {{u"id"_s, person.id},
            {u"key"_s, u"d:"_s + person.id},
            {u"name"_s, person.name},
            {u"ownName"_s, person.ownName},
            {u"avatar"_s, PictureProvider::source(m_messages->account(), person.avatar)},
            {u"largeAvatar"_s, PictureProvider::source(m_messages->account(), person.largeAvatar.isEmpty() ? person.avatar : person.largeAvatar)},
            {u"about"_s, person.about},
            {u"birthday"_s, person.birthday},
            {u"gender"_s, person.gender == Person::Male     ? words(u"person.male"_s)
                          : person.gender == Person::Female ? words(u"person.female"_s)
                                                            : QString()},
            {u"cover"_s, PictureProvider::source(m_messages->account(), person.cover)},
            {u"phone"_s, phoneText(person.phone)},
            {u"groups"_s, groups},
            {u"isFriend"_s, person.isFriend},
            {u"isBlocked"_s, person.isBlocked},
            {u"isOfficial"_s, person.isOfficial},
            {u"words"_s, person.words},
            {u"suggestion"_s, person.suggestion}};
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
