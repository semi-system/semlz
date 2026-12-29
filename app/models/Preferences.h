#pragma once

#include <QObject>
#include <QUrl>
#include <QVariantMap>
#include <QtQmlIntegration/qqmlintegration.h>

class QJSEngine;
class QQmlEngine;

// Every choice a person can make about the application. A new one takes a property here, its default
// below, and a row on a page of SettingsView; saving and loading go by the list of properties.
class Preferences : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    // The code of a language, or nothing for that of the system.
    Q_PROPERTY(QString language MEMBER m_language NOTIFY changed)
    // Looks: "system", "light" or "dark"; the size of message texts in pixels.
    Q_PROPERTY(QString theme MEMBER m_theme NOTIFY changed)
    Q_PROPERTY(int textSize MEMBER m_textSize NOTIFY changed)
    Q_PROPERTY(bool compactList MEMBER m_compactList NOTIFY changed)
    // Of the list of conversations and of the panel beside one, before the window gets too narrow for it.
    Q_PROPERTY(int listWidth MEMBER m_listWidth NOTIFY changed)
    Q_PROPERTY(int panelWidth MEMBER m_panelWidth NOTIFY changed)
    // Frames per second at most, 0 for what the display does, or -1 for no limit, which holds from the next start.
    Q_PROPERTY(int frameRate MEMBER m_frameRate NOTIFY changed)

    // Whether the text in a picture is read as soon as it is opened, or only when asked for. Chosen in the picture viewer.
    Q_PROPERTY(bool readPictures MEMBER m_readPictures NOTIFY changed)

    // Whether the service is asked what is behind a link that is being written.
    Q_PROPERTY(bool previewLinks MEMBER m_previewLinks NOTIFY changed)
    // Whether stickers are offered that fit what is being written.
    Q_PROPERTY(bool suggestStickers MEMBER m_suggestStickers NOTIFY changed)

    // Faces that were chosen from the panel, the latest first, some of them by the signs of the service.
    Q_PROPERTY(QStringList recentFaces MEMBER m_recentFaces NOTIFY changed)

    // Whether conversations can be encrypted from here. Not in the settings yet, because it was not tried enough.
    Q_PROPERTY(bool encryption MEMBER m_encryption NOTIFY changed)
    // Whether calls to us ring here, or only on the phone.
    Q_PROPERTY(bool takeCalls MEMBER m_takeCalls NOTIFY changed)
    // Whether calls in groups ring here. Not in the settings yet, because nobody has tried it with the real service.
    Q_PROPERTY(bool groupCalls MEMBER m_groupCalls READ groupCalls NOTIFY changed)
    // As the system knows them, or empty for those that it prefers.
    Q_PROPERTY(QString microphone MEMBER m_microphone READ microphone NOTIFY changed)
    Q_PROPERTY(QString loudspeaker MEMBER m_loudspeaker READ loudspeaker NOTIFY changed)
    Q_PROPERTY(QString camera MEMBER m_camera READ camera NOTIFY changed)

    // Whether our picture in calls may be made with OpenH264, which comes from Cisco.
    Q_PROPERTY(bool openH264 MEMBER m_openH264 READ openH264 NOTIFY changed)
    // Whether somebody has read that the other side is not told of a recording.
    Q_PROPERTY(bool knowsTaping MEMBER m_knowsTaping NOTIFY changed)
    Q_PROPERTY(bool startWithSystem MEMBER m_startWithSystem NOTIFY changed)
    // Whether closing the window only puts the application away.
    Q_PROPERTY(bool stayInTray MEMBER m_stayInTray NOTIFY changed)

    // Whether to ask once a day if there is a newer version.
    Q_PROPERTY(bool lookForUpdates MEMBER m_lookForUpdates NOTIFY changed)
    // Where files go that are saved, and calls that are kept. Empty is where the system wants downloads, and films.
    Q_PROPERTY(QString downloads MEMBER m_downloads NOTIFY changed)
    Q_PROPERTY(QString recordings MEMBER m_recordings NOTIFY changed)
    // How much room the pictures of each account may take, in megabytes.
    Q_PROPERTY(int pictureRoom MEMBER m_pictureRoom READ pictureRoom NOTIFY changed)
    // Whether pictures are fetched as soon as they arrive, so that they are here even if they are recalled.
    Q_PROPERTY(bool fetchAhead MEMBER m_fetchAhead NOTIFY changed)
    // How much of the log is kept: so many days, and so many megabytes.
    Q_PROPERTY(int logDays MEMBER m_logDays READ logDays NOTIFY changed)
    Q_PROPERTY(int logSize MEMBER m_logSize READ logSize NOTIFY changed)

    Q_PROPERTY(bool notify MEMBER m_notify NOTIFY changed)
    // Whether notifications show who wrote what.
    Q_PROPERTY(bool notifyContent MEMBER m_notifyContent NOTIFY changed)

    // Whether Enter sends, or only together with Ctrl.
    Q_PROPERTY(bool enterSends MEMBER m_enterSends NOTIFY changed)

    // Minutes without a touch until a set code is asked for again, or 0 for never.
    Q_PROPERTY(int lockAfter MEMBER m_lockAfter NOTIFY changed)

    // What others learn of us. What we see of them never depends on it.
    Q_PROPERTY(bool tellSeen MEMBER m_tellSeen NOTIFY changed)
    Q_PROPERTY(bool tellTyping MEMBER m_tellTyping NOTIFY changed)
    // Whether it is shown when friends were here last.
    Q_PROPERTY(bool showPresence MEMBER m_showPresence NOTIFY changed)
    // Messages that were taken back: "ask" keeps them covered until asked, "show" always shows what
    // they said, "hide" leaves them out.
    Q_PROPERTY(QString recalled MEMBER m_recalled NOTIFY changed)
    // Whether a line stands where a message was removed here, from which it can be brought back.
    Q_PROPERTY(bool showRemoved MEMBER m_showRemoved NOTIFY changed)

public:
    // There is one, and it exists before QML asks for it.
    static Preferences &instance();
    static Preferences *create(QQmlEngine *, QJSEngine *);

    // Reads the choices from a file and keeps them there from now on. Without a call to it nothing
    // is saved.
    void keepIn(const QString &file);
    // From now on, those that every account has for itself are those of this one. Empty is nobody's.
    void useAccount(const QString &account);
    // The same for one that is not shown.
    QVariant choiceOf(const QString &account, const char *choice) const;
    Q_INVOKABLE void reset();

    // For "downloads" or "recordings": the chosen folder, or the usual one while that is not there.
    QString folder(const char *choice) const;
    // The same as somebody would read it.
    Q_INVOKABLE QString place(const QString &choice) const;
    Q_INVOKABLE void setFolder(const QString &choice, const QUrl &folder);

    QString language() const { return m_language; }
    QString theme() const { return m_theme; }
    int frameRate() const { return m_frameRate; }
    QString microphone() const { return m_microphone; }
    QString loudspeaker() const { return m_loudspeaker; }
    QString camera() const { return m_camera; }
    bool openH264() const { return m_openH264; }
    bool groupCalls() const { return m_groupCalls; }
    bool startWithSystem() const { return m_startWithSystem; }
    bool stayInTray() const { return m_stayInTray; }
    bool lookForUpdates() const { return m_lookForUpdates; }
    int pictureRoom() const { return m_pictureRoom; }
    int textSize() const { return m_textSize; }
    int logDays() const { return m_logDays; }
    int logSize() const { return m_logSize; }
    bool notify() const { return m_notify; }
    int lockAfter() const { return m_lockAfter; }
    bool notifyContent() const { return m_notifyContent; }

signals:
    void changed();

private:
    Preferences();
    void save();
    QString fileOf(const QString &account) const;

    QString m_language;
    QString m_theme = QStringLiteral("system");
    int m_textSize = 15;
    bool m_compactList = false;
    int m_listWidth = 320;
    int m_panelWidth = 300;
    int m_frameRate = 0;
    bool m_readPictures = false;
    bool m_previewLinks = true;
    bool m_suggestStickers = true;
    QStringList m_recentFaces;
    bool m_encryption = false;
    bool m_takeCalls = true;
    bool m_groupCalls = false;
    QString m_microphone;
    QString m_loudspeaker;
    QString m_camera;
    bool m_openH264 = true;
    bool m_knowsTaping = false;
    bool m_startWithSystem = false;
    bool m_stayInTray = true;
    bool m_lookForUpdates = true;
    QString m_downloads;
    QString m_recordings;
    int m_pictureRoom = 500;
    bool m_fetchAhead = false;
    int m_logDays = 14;
    int m_logSize = 2;
    bool m_notify = true;
    bool m_notifyContent = true;
    bool m_enterSends = true;
    int m_lockAfter = 15;
    bool m_tellSeen = true;
    bool m_tellTyping = true;
    bool m_showPresence = true;
    QString m_recalled = QStringLiteral("ask");
    bool m_showRemoved = false;

    QString m_file;
    QVariantMap m_defaults;
    QString m_account;
    // What an account has that has chosen nothing else.
    QVariantMap m_forEveryone;
};
