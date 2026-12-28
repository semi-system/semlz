#pragma once

#include "CoreClient.h"

#include <QDir>
#include <QPointer>
#include <QTimer>
#include <QtQmlIntegration/qqmlintegration.h>

class QJSEngine;
class QQmlEngine;

// Tells of newer versions of the application, and gets them. Whoever is asked learns nothing about the person.
class Updater : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(State state READ state NOTIFY changed)
    // The newer one, or empty.
    Q_PROPERTY(QString version READ version NOTIFY changed)
    // Of the download, from 0 to 1.
    Q_PROPERTY(qreal progress READ progress NOTIFY changed)
    // Whether it can be installed from here, or only its page be opened.
    Q_PROPERTY(bool installs READ installs NOTIFY changed)

public:
    // `Current` if the last answer was that there is nothing newer.
    enum State { Idle, Looking, Current, Available, Fetching, Ready, Failed };
    Q_ENUM(State)

    // There is one, and it exists before QML asks for it.
    static Updater &instance();
    static Updater *create(QQmlEngine *, QJSEngine *);
    // Starts the installer, which goes on when we have ended. The last argument may have spaces, but it wants that without
    // marks around it.
    static bool run(const QString &installer, const QStringList &arguments);

    // `ending` is that of the installer for this system, or empty if there is none that can be run from here.
    // It is fetched into `folder`, and installs into `place`, where the application is now.
    void start(CoreClient *core, const QString &current, const QString &ending, const QString &folder, const QDir &place);
    // Looks now and every day, as long as the person wants that.
    void keepLooking();

    State state() const { return m_state; }
    QString version() const { return m_release.version; }
    qreal progress() const { return m_progress; }
    bool installs() const { return !m_ending.isEmpty(); }

    Q_INVOKABLE void look();
    // Installs the newer version, or opens its page.
    Q_INVOKABLE void get();
    Q_INVOKABLE void openPage() const;
    // The installer could not be started.
    void refused();
    // Not a word about this version until the next start.
    Q_INVOKABLE void dismiss();

signals:
    void changed();
    // The installer is there and was checked. Whoever runs it has to end the application.
    void ready(const QString &installer, const QStringList &arguments);

private:
    Updater() = default;
    void set(State state);

    QPointer<CoreClient> m_core;
    QTimer m_daily;
    QString m_current;
    QString m_ending;
    QString m_folder;
    QDir m_place;
    QString m_dismissed;
    NewVersion m_release;
    State m_state = Idle;
    qreal m_progress = 0;
    quint64 m_request = 0;
};
