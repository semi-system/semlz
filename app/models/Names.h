#pragma once

#include <QImage>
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
    // Lower case without accents, for comparing.
    Q_INVOKABLE static QString plain(const QString &text);
    // Always the same number below `count` for the same name.
    Q_INVOKABLE static int tint(const QString &name, int count);
    // Outside of QML, as Avatar.qml draws it: a round picture with the first letter.
    static QImage face(const QString &name, int side);
};
