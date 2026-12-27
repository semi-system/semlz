#pragma once

#include <QDBusConnection>
#include <QImage>
#include <QObject>
#include <QVariantMap>

// Asks the desktop for a picture of all displays, where programs may not look at them by themselves. The
// desktop may ask the person first.
class PortalShot : public QObject
{
    Q_OBJECT

public:
    explicit PortalShot(const QDBusConnection &bus, QObject *parent = nullptr);

    // Does nothing while an answer is awaited.
    void ask();
    // The part of each display, whose places are in the units of the desktop.
    static QList<QImage> split(const QImage &all, const QRect &desktop, const QList<QRect> &displays);

signals:
    void taken(const QImage &image);
    void refused();

private slots:
    void answer(uint response, const QVariantMap &results);

private:
    void listen(const QString &path);
    void end();

    QDBusConnection m_bus;
    QString m_path; // of the question that is open
};
