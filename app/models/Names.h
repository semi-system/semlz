#pragma once

#include <QObject>
#include <QtQmlIntegration/qqmlintegration.h>

// How to draw someone who has no picture.
class Names : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

public:
    using QObject::QObject;

    // The first letter in upper case, or the whole first character if there is no letter.
    Q_INVOKABLE static QString initial(const QString &name);
    // Always the same number below `count` for the same name.
    Q_INVOKABLE static int tint(const QString &name, int count);
};
