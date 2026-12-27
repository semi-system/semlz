#pragma once

#include <QImage>
#include <QList>
#include <QObject>
#include <QQuickImageProvider>
#include <QScreen>
#include <QUrl>
#include <QVariantList>
#include <QtQmlIntegration/qqmlintegration.h>

#include <memory>

#include "ShotMarks.h"

// Takes pictures of all displays, from which a part can be cut out.
class ScreenGrab : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    // False where programs may not look at the screen by themselves, as with Wayland.
    Q_PROPERTY(bool available READ available CONSTANT)
    // One for each display while something is being cut out: `screen` and `source`.
    Q_PROPERTY(QVariantList shots READ shots NOTIFY shotsChanged)

public:
    explicit ScreenGrab(QObject *parent = nullptr);
    ~ScreenGrab() override;

    static bool available();
    QVariantList shots() const { return m_shots; }

    // Fails if the system refuses.
    Q_INVOKABLE bool take();
    // Cuts out a part of a shot, given in parts of its size, with what was drawn onto it, and forgets all of
    // them. Empty if that is too small to be meant or cannot be saved.
    Q_INVOKABLE QUrl cut(int shot, const QRectF &part, const ShotMarks *marks = nullptr);
    QImage image(int shot) const { return m_images->value(shot); }
    Q_INVOKABLE void forget();

    // As if it had been taken from the displays. For tests.
    void show(const QList<QImage> &images, const QList<QScreen *> &screens);

signals:
    void shotsChanged();

private:
    class Provider;
    QVariantList m_shots;
    std::shared_ptr<QList<QImage>> m_images;
    QString m_name;
};
