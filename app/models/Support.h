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

public:
    // The log of this run. Without one, there is nothing to open.
    static void setLog(const QString &file);

    // The form for a new report, in which the version and the system are filled in.
    static QUrl reportPage(const QString &version, const QString &system);

    Q_INVOKABLE void report() const;
    Q_INVOKABLE void openLog() const;
    Q_INVOKABLE void openPrivacy() const;
};
