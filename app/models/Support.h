#pragma once

#include <QObject>
#include <QUrl>
#include <QtQmlIntegration/qqmlintegration.h>

// Where somebody turns to when something does not work.
class Support : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(QString website READ website CONSTANT)

public:
    // The log of this run. Without one, there is nothing to save.
    static void setLog(const QString &file);
    // The notes about the last crash, which go with the log. `isNew` if nobody has heard of it yet.
    static void setCrash(const QString &file, bool isNew);
    // Whether the run before this one has crashed. Only the first one who asks is told.
    Q_INVOKABLE static bool takeCrash();
    // What of a message by Qt may stand in the log: where in our interface it was and what kind of trouble, or that the
    // display has lost everything. Empty if it is about something else. What is shown there could be anybody's words.
    static QString trouble(const QString &message);

    // The form for a new report, in which the version and the system are filled in.
    static QUrl reportPage(const QString &version, const QString &system);

    static QString website();
    Q_INVOKABLE void openWebsite() const;
    Q_INVOKABLE void report() const;
    // Writes a copy of the log to a place that somebody has chosen, with what is older than this run.
    Q_INVOKABLE void saveLog(const QUrl &file);
    Q_INVOKABLE QUrl placeForLog() const;
    Q_INVOKABLE void openPrivacy() const;

signals:
    void logSaved(const QString &path);
    void logNotSaved();
};
