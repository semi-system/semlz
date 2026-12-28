#pragma once

#include "MessageModel.h"

#include <QVariantList>

// Finds people, shows who they are, and makes friends.
class People : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // Who was looked for: `id`, `key`, `name`, `ownName`, `avatar`, `largeAvatar`, `about`, `birthday`, `gender` and `phone` in words,
    // `cover`, `groups` with their keys, `isFriend`, `isBlocked`,
    // `isSelf`, `asked` by us, `asking` themselves with `words`. Empty if there is nobody.
    Q_PROPERTY(QVariantMap person READ person NOTIFY personChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY personChanged)
    // The same for requests by others and by us.
    Q_PROPERTY(QVariantList received READ received NOTIFY requestsChanged)
    Q_PROPERTY(QVariantList sent READ sent NOTIFY requestsChanged)
    // Those whom the service thinks we may know, with `suggestion`.
    Q_PROPERTY(QVariantList suggested READ suggested NOTIFY requestsChanged)
    // Groups that others want us in: `id`, `name`, `avatar`, `by`, and `waits` once we have said yes and someone
    // there has to agree.
    Q_PROPERTY(QVariantList invitations READ invitations NOTIFY requestsChanged)
    // Friends whose messages we refuse: `id`, `name` and `avatar`. Known once `loadBlocked` has brought them.
    Q_PROPERTY(QVariantList blocked READ blocked NOTIFY blockedChanged)
    Q_PROPERTY(bool blockedKnown READ blockedKnown NOTIFY blockedChanged)
    // Something is being asked of the server.
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    // Whether we refuse the messages of the person whose conversation is open. The service is asked each time one is opened.
    Q_PROPERTY(bool blockedHere READ blockedHere NOTIFY blockedHereChanged)

public:
    enum Deed { Ask, TakeBack, Accept, Reject, Remove, Block, Unblock, Rename, Dismiss };
    Q_ENUM(Deed)

    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QVariantMap person() const { return m_person; }
    bool loading() const { return m_looking != 0; }
    QVariantList received() const { return m_received; }
    QVariantList sent() const { return m_sent; }
    QVariantList suggested() const { return m_suggested; }
    QVariantList invitations() const { return m_invitations; }
    QVariantList blocked() const { return m_blocked; }
    bool blockedKnown() const { return m_blockedKnown; }
    bool blockedHere() const { return m_refused.contains(here()); }
    bool busy() const { return !m_deeds.isEmpty() || m_answering; }

    // Whether this could be a whole phone number. Only then it is worth a question.
    Q_INVOKABLE static bool isPhone(const QString &text);
    // "+84 900 000 001", or as it is if it comes from elsewhere.
    static QString phoneText(const QString &phone);
    Q_INVOKABLE void find(const QString &phone);
    Q_INVOKABLE void show(const QString &id);
    Q_INVOKABLE void close();
    Q_INVOKABLE void loadBlocked();
    Q_INVOKABLE void loadInvitations();
    Q_INVOKABLE void answerInvitation(const QString &group, bool yes);
    // Sends the card of someone to these conversations.
    Q_INVOKABLE void share(const QString &id, const QStringList &conversationKeys);
    // `words` go with Ask, are the name for Rename, and the `suggestion` for Dismiss.
    Q_INVOKABLE void act(const QString &id, Deed deed, const QString &words = {});

signals:
    void messagesChanged();
    void personChanged();
    void requestsChanged();
    void blockedChanged();
    void blockedHereChanged();
    void busyChanged();
    void nobodyFound();
    void lookingFailed();
    void failed(Deed deed);
    void invitationFailed();
    void done(Deed deed);
    void shared();
    void sharingFailed();

private:
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }
    void loadRequests();
    // The id of whoever the open conversation is with, or empty.
    QString here() const;
    void askHere();
    void refuse(const QString &id, bool refused);
    void look(quint64 request);
    QVariantMap toMap(const Person &person) const;
    void update();

    QPointer<MessageModel> m_messages;
    Person m_found;
    QVariantMap m_person;
    QVariantList m_received;
    QVariantList m_sent;
    QVariantList m_suggested;
    quint64 m_looking = 0;
    quint64 m_requests = 0;
    QVariantList m_blocked;
    QVariantList m_invitations;
    quint64 m_invitationsRequest = 0;
    quint64 m_answering = 0;
    quint64 m_blockedRequest = 0;
    QSet<QString> m_refused; // ids of those that are known to be blocked
    QSet<QString> m_officials; // ids of those that are known to be no person
    QPair<quint64, QString> m_hereRequest;
    bool m_blockedKnown = false;
    bool m_known = false;
    QSet<quint64> m_cards;
    QHash<quint64, QPair<Deed, QString>> m_deeds;
};
