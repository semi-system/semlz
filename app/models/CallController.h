#pragma once

#include "CoreClient.h"

#include <QPointer>
#include <QTimer>
#include <QtQmlIntegration/qqmlintegration.h>

// The call that is going on or rings, of whatever account, or how the last one has ended.
class CallController : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    Q_PROPERTY(Step step READ step NOTIFY changed)
    // Whether there is something to show, which is also so for a moment after the end.
    Q_PROPERTY(bool active READ active NOTIFY changed)
    // Whether it goes on, so that no other can begin.
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(bool incoming READ incoming NOTIFY changed)
    // Whoever calls wants to be seen as well.
    Q_PROPERTY(bool video READ video NOTIFY changed)
    // Of the picture of the other side. Empty if there is none, or nobody may see it.
    Q_PROPERTY(QSize sight READ sight NOTIFY changed)
    Q_PROPERTY(Showing showing READ showing NOTIFY changed)
    // It is a screen that they see, and not us.
    Q_PROPERTY(bool showsScreen READ showsScreen NOTIFY changed)
    // The names of the screens that can be shown. None where programs may not look at them by themselves.
    Q_PROPERTY(QStringList screens READ screens NOTIFY screensChanged)
    // Of our own picture, or empty if there is none.
    Q_PROPERTY(QSize ownSight READ ownSight NOTIFY changed)
    // Whether the call is being kept in a file, and how long that is.
    Q_PROPERTY(bool taping READ taping NOTIFY changed)
    Q_PROPERTY(QString tapeTime READ tapeTime NOTIFY changed)
    // The name of the last file that is whole, or empty.
    Q_PROPERTY(QString tapeName READ tapeName NOTIFY changed)
    Q_PROPERTY(bool tapeFailed READ tapeFailed NOTIFY changed)
    // Empty as long as nobody knows, or if nobody may see it.
    Q_PROPERTY(QString name READ name NOTIFY changed)
    Q_PROPERTY(QString avatar READ avatar NOTIFY changed)
    // It is the call of a group: `name` and `avatar` are those of the group.
    Q_PROPERTY(bool inGroup READ inGroup NOTIFY changed)
    // Who takes part in it beside us, in words.
    Q_PROPERTY(QString others READ others NOTIFY changed)
    // The same as { partner, name, avatar, silent, sight }, and whether any of them is seen.
    Q_PROPERTY(QVariantList partners READ partners NOTIFY changed)
    Q_PROPERTY(bool seesPartners READ seesPartners NOTIFY changed)
    // Who else of the group can be asked in, as { id, name, avatar }. Empty if there is no more room.
    Q_PROPERTY(QVariantList absent READ absent NOTIFY changed)
    Q_PROPERTY(bool couldNotAdd READ couldNotAdd NOTIFY changed)
    // Everybody who calls, as { number, name, avatar, info }, if there is more than one call at once.
    Q_PROPERTY(QVariantList waiting READ waiting NOTIFY changed)
    // What is happening, in words, or how long they have been talking.
    Q_PROPERTY(QString status READ status NOTIFY changed)
    Q_PROPERTY(bool muted READ muted NOTIFY changed)
    // Neither side hears or sees the other until it is taken back.
    Q_PROPERTY(bool held READ held NOTIFY changed)
    // Nobody hears us, because there is no microphone.
    Q_PROPERTY(bool deaf READ deaf NOTIFY changed)
    // The other side has turned its microphone off.
    Q_PROPERTY(bool silentThere READ silentThere NOTIFY changed)
    Q_PROPERTY(bool weak READ weak NOTIFY changed)
    // How loud it is here, from 0 to 1.
    Q_PROPERTY(qreal level READ level NOTIFY levelChanged)
    // What is plugged in, as {id, name}. Known once `findDevices` has answered.
    Q_PROPERTY(QVariantMap devices READ devices NOTIFY devicesChanged)
    // Who calls is nobody's business while the application is locked.
    Q_PROPERTY(bool discreet READ discreet WRITE setDiscreet NOTIFY changed)

public:
    // The same order as in the core. From HungUp on it is over.
    enum Step { None, Calling, Ringing, Connecting, Talking, HungUp, GivenUp, Declined, NoAnswer, Elsewhere, Refused, Lost, NoDevice };
    Q_ENUM(Step)
    // The same order as in the core.
    enum Showing { Off, Preparing, On, NoCamera, NoCoder, NoScreen };
    Q_ENUM(Showing)

    explicit CallController(CoreClient *core = nullptr, QObject *parent = nullptr);

    Step step() const { return Step(m_call.step); }
    bool active() const { return step() != None; }
    bool busy() const { return active() && step() < HungUp; }
    bool incoming() const { return m_call.incoming; }
    bool video() const { return m_call.video; }
    QSize sight() const { return m_discreet ? QSize() : m_call.sight; }
    // The one to be seen now, or none if it is still the last one.
    QImage takePicture(bool own, quint32 partner = 0)
    {
        return !m_core ? QImage() : partner ? m_core->takePartnerPicture(partner) : own ? m_core->takeOwnPicture() : m_core->takeCallPicture();
    }
    Showing showing() const { return Showing(m_call.showing); }
    bool showsScreen() const { return m_call.showsScreen; }
    QStringList screens() const;
    QSize ownSight() const { return m_call.ownSight; }
    bool taping() const { return m_call.tapeSeconds >= 0; }
    QString tapeTime() const;
    QString tapeName() const;
    bool tapeFailed() const { return m_call.tapeFailed; }
    QString name() const { return m_discreet ? QString() : m_name; }
    QString avatar() const { return m_discreet ? QString() : m_avatar; }
    QVariantList waiting() const;
    bool inGroup() const { return m_call.inGroup; }
    QString others() const;
    QVariantList partners() const;
    bool seesPartners() const;
    QSize sightOf(quint32 partner) const;
    QVariantList absent() const;
    bool couldNotAdd() const { return m_call.couldNotAdd; }
    QString status() const;
    bool muted() const { return m_call.muted; }
    bool held() const { return m_call.held; }
    bool deaf() const { return m_call.deaf; }
    bool silentThere() const { return m_call.silentThere; }
    bool weak() const { return m_call.weak; }
    qreal level() const { return m_call.level / 255.0; }
    bool discreet() const { return m_discreet; }
    void setDiscreet(bool discreet);

    // Whether this is a conversation with one other person.
    Q_INVOKABLE static bool canCall(const QString &conversationKey, const QString &notesKey);
    // `shows` whether they are to see us.
    QString account() const { return m_call.account; }
    Q_INVOKABLE void call(const QString &account, const QString &conversationKey, bool shows = false);
    // The keys of those in the group who are to be called.
    Q_INVOKABLE void callGroup(const QString &account, const QString &conversationKey, const QStringList &people, bool shows = false);
    // Asks somebody of `absent` in.
    Q_INVOKABLE void add(const QString &person);
    // With us, there may be no more in one call.
    static constexpr int MostInGroup = 5;
    Q_INVOKABLE void show(bool shows);
    // Counted as in `screens`.
    Q_INVOKABLE void showScreen(int index);
    // Keeps the call in a file, in the folder that was chosen for it.
    Q_INVOKABLE void tape(bool on);
    // Opens the folder where the last file is.
    Q_INVOKABLE void openTape();
    // Looks for microphones, loudspeakers and cameras.
    Q_INVOKABLE void findDevices();
    QVariantMap devices() const { return m_devices; }
    // What Cisco wants people to be able to read about OpenH264.
    Q_INVOKABLE static QString codecTerms();
    Q_INVOKABLE void accept();
    // Picks up one of `waiting`. A call that goes on ends before that, and the others wait without a sound.
    Q_INVOKABLE void pick(quint64 number);
    Q_INVOKABLE void decline(quint64 number);
    // Also gives up or declines.
    Q_INVOKABLE void hangUp();
    Q_INVOKABLE void setMuted(bool muted);
    Q_INVOKABLE void hold(bool held);
    // Takes the end away.
    Q_INVOKABLE void dismiss();

signals:
    void changed();
    void levelChanged();
    void devicesChanged();
    void screensChanged();
    // It never began, for example because there is no connection.
    void failed();

private:
    void refresh();
    void findName();
    // What is known of somebody without asking.
    const ContactRow *contactOf(const QString &person) const;
    QString nameOf(const QString &person) const;

    // Gives everybody in a group a face and a name for a recording, once they are known.
    void dress();
    // Asks who it is unless that is known. `key` is that of a conversation.
    void look(const QString &account, const QString &key);

    QPointer<CoreClient> m_core;
    CallRow m_call;
    QList<CallRow> m_ringing;
    // Names and pictures of those who call at the same time, by account and key.
    using Known = std::pair<QString, QString>;
    QHash<Known, Known> m_known;
    QHash<quint64, Known> m_asked;
    QString m_name;
    QString m_avatar;
    bool m_discreet = false;
    quint64 m_request = 0;
    quint64 m_person = 0;
    quint64 m_group = 0;
    // Of those in a group. Friends come first.
    QList<GroupMember> m_members;
    // Who has which name in a recording, and of which call.
    QHash<quint32, QString> m_dressed;
    quint64 m_dressedFor = 0;
    QList<ContactRow> m_contacts;
    quint64 m_search = 0;
    QVariantMap m_devices;
    QTimer m_clock;
    QTimer m_end;
};
