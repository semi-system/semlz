#pragma once

#include "MessageModel.h"

#include <QUrl>
#include <QVariantList>

// Who is in a group, how it is set, and what can be done about it. Also makes new groups and joins others.
class Groups : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // The conversation of the group to look at, or empty. Anything but a group is none.
    Q_PROPERTY(QString key READ key WRITE setKey NOTIFY keyChanged)
    // `id`, `name`, `avatar`, `about`, `total`, `role`, `manages`, `mayRename`, `link`. Empty until it is known.
    Q_PROPERTY(QVariantMap group READ group NOTIFY groupChanged)
    // `id`, `name`, `avatar`, `role`, `removable` by us.
    Q_PROPERTY(QVariantList members READ members NOTIFY membersChanged)
    // Those who want to join.
    Q_PROPERTY(QVariantList waiting READ waiting NOTIFY membersChanged)
    // Those who may not come back, if we manage the group.
    Q_PROPERTY(QVariantList blocked READ blocked NOTIFY membersChanged)
    // Whether each Setting is on.
    Q_PROPERTY(QVariantList settings READ settings NOTIFY groupChanged)
    // The group that a link leads to: like `group`, and `waits` if someone there has to agree. Empty if there is none.
    Q_PROPERTY(QVariantMap offered READ offered NOTIFY offeredChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY loadingChanged)
    // Something is being asked of the server.
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)

public:
    enum Role { Owner, Deputy, Member };
    Q_ENUM(Role)
    enum Setting { NamesLocked, AdminsMarked, PinsLocked, HistoryShared, JoinApproval, NotesLocked, PollsLocked, WritingLocked };
    Q_ENUM(Setting)
    enum Deed { Add, Remove, Rename, Promote, Demote, HandOver, Leave, LeaveSilently, Dissolve, OpenLink, CloseLink, LetIn, TurnAway, Block, Unblock };
    Q_ENUM(Deed)
    enum Trouble { Refused, Partly, HasToWait, NoSuchGroup, BadPicture, NoAnswer };
    Q_ENUM(Trouble)

    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QString key() const { return m_key; }
    void setKey(const QString &key);
    QVariantMap group() const { return m_group; }
    QVariantList members() const { return m_members; }
    QVariantList waiting() const { return m_waiting; }
    QVariantList blocked() const { return m_blocked; }
    QVariantList settings() const { return m_settings; }
    QVariantMap offered() const { return m_offered; }
    bool loading() const { return m_loading != 0; }
    bool busy() const { return !m_deeds.isEmpty(); }

    // In the group with that key. `people` are ids or keys of people, and `words` is the name for Rename.
    Q_INVOKABLE void act(Deed deed, const QStringList &people = {}, const QString &words = {});
    Q_INVOKABLE void set(Setting setting, bool on);
    // The middle of the picture is used.
    Q_INVOKABLE void setPicture(const QUrl &file);
    Q_INVOKABLE void create(const QString &name, const QStringList &people);
    // Whether a link leads to a group. Such links are looked at here instead of in the browser.
    Q_INVOKABLE static bool isLink(const QString &url);
    Q_INVOKABLE void look(const QString &link);
    Q_INVOKABLE void join();
    Q_INVOKABLE void forgetOffer();

signals:
    void messagesChanged();
    void keyChanged();
    void groupChanged();
    void membersChanged();
    void offeredChanged();
    void loadingChanged();
    void busyChanged();
    void troubled(Trouble trouble);
    // We are not in the group any more.
    void left();
    void created(const QString &key);

private:
    enum class Kind { Act, Leave, Create, Look, Join };
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }
    QString id() const { return m_key.sliced(2); }
    QVariantMap toMap(const Group &group) const;
    QVariantList toList(const Group &group, const QList<GroupMember> &members) const;
    void load();
    void take(const Group &group);
    void start(quint64 request, Kind kind);
    void finish(quint64 request, Kind kind, int errorCode);

    QPointer<MessageModel> m_messages;
    QString m_key;
    QVariantMap m_group;
    QVariantList m_members;
    QVariantList m_waiting;
    QVariantList m_blocked;
    QVariantList m_settings;
    QVariantMap m_offered;
    quint64 m_loading = 0;
    QHash<quint64, Kind> m_deeds;
};
