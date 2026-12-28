#include "ScreenGrab.h"

#include "MessageModel.h"
#ifdef HAS_PORTAL
#include "PortalShot.h"
#endif

#include <QGuiApplication>
#include <QPixmap>
#include <QQmlEngine>

using namespace Qt::StringLiterals;

// Addresses are image://<name>/<place>/<round>.
class ScreenGrab::Provider : public QQuickImageProvider
{
public:
    explicit Provider(std::shared_ptr<QList<QImage>> images)
        : QQuickImageProvider(QQuickImageProvider::Image), m_images(std::move(images))
    {
    }
    QImage requestImage(const QString &id, QSize *size, const QSize &) override
    {
        const QImage image = m_images->value(id.section(u'/', 0, 0).toInt());
        if (size)
            *size = image.size();
        return image;
    }

private:
    std::shared_ptr<QList<QImage>> m_images;
};

ScreenGrab::ScreenGrab(QObject *parent) : QObject(parent), m_images(std::make_shared<QList<QImage>>()) { }

ScreenGrab::~ScreenGrab()
{
    if (QQmlEngine *engine = qmlEngine(this); engine && !m_name.isEmpty())
        engine->removeImageProvider(m_name);
}

void ScreenGrab::take()
{
    // There, programs may not look at the screen by themselves.
    if (QGuiApplication::platformName().startsWith(u"wayland")) {
        askDesktop();
        return;
    }
    QList<QImage> images;
    QList<QScreen *> screens;
    for (QScreen *screen : QGuiApplication::screens()) {
        const QImage image = screen->grabWindow(0).toImage();
        if (image.isNull())
            continue;
        images.append(image);
        screens.append(screen);
    }
    if (images.isEmpty())
        emit refused();
    else
        show(images, screens);
}

void ScreenGrab::askDesktop()
{
#ifdef HAS_PORTAL
    if (!m_portal) {
        auto *portal = new PortalShot(QDBusConnection::sessionBus(), this);
        connect(portal, &PortalShot::refused, this, &ScreenGrab::refused);
        connect(portal, &PortalShot::taken, this, [this](const QImage &all) {
            const QList<QScreen *> screens = QGuiApplication::screens();
            QList<QRect> places;
            for (const QScreen *screen : screens)
                places.append(screen->geometry());
            show(PortalShot::split(all, QGuiApplication::primaryScreen()->virtualGeometry(), places), screens);
        });
        m_portal = portal;
    }
    static_cast<PortalShot *>(m_portal)->ask();
#else
    emit refused();
#endif
}

void ScreenGrab::show(const QList<QImage> &images, const QList<QScreen *> &screens)
{
    static int rounds = 0;
    ++rounds;
    *m_images = images;
    if (m_name.isEmpty()) {
        m_name = u"screen%1"_s.arg(rounds);
        qmlEngine(this)->addImageProvider(m_name, new Provider(m_images));
    }
    m_shots.clear();
    for (qsizetype place = 0; place < images.size(); ++place) {
        m_shots.append(QVariantMap{{u"screen"_s, QGuiApplication::screens().indexOf(screens.value(place))},
                                   {u"source"_s, u"image://%1/%2/%3"_s.arg(m_name).arg(place).arg(rounds)}});
    }
    emit shotsChanged();
}

QUrl ScreenGrab::cut(int shot, const QRectF &part, const ShotMarks *marks)
{
    QImage image = m_images->value(shot);
    if (marks)
        marks->drawOnto(image);
    const QRectF inside = part.normalized() & QRectF(0, 0, 1, 1);
    const QRect pixels = QRectF(inside.x() * image.width(), inside.y() * image.height(), inside.width() * image.width(),
                                inside.height() * image.height()).toRect() & image.rect();
    const QUrl file = pixels.width() < 5 || pixels.height() < 5 ? QUrl() : MessageModel::keepPicture(image.copy(pixels));
    forget();
    return file;
}

void ScreenGrab::forget()
{
    // What was on the screen is nobody's business any longer.
    m_images->clear();
    if (m_shots.isEmpty())
        return;
    m_shots.clear();
    emit shotsChanged();
}
