#include "PortalShot.h"

#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QFile>
#include <QUrl>

using namespace Qt::StringLiterals;

namespace {
const QString Service = u"org.freedesktop.portal.Desktop"_s;
const QString Request = u"org.freedesktop.portal.Request"_s;
}

PortalShot::PortalShot(const QDBusConnection &bus, QObject *parent) : QObject(parent), m_bus(bus) { }

void PortalShot::ask()
{
    if (!m_path.isEmpty())
        return;
    static int rounds = 0;
    const QString token = u"shot%1"_s.arg(++rounds);
    // The answer comes from an object whose name is known beforehand, so that it cannot be missed.
    listen(u"/org/freedesktop/portal/desktop/request/%1/%2"_s.arg(m_bus.baseService().mid(1).replace(u'.', u'_'), token));
    QDBusMessage call = QDBusMessage::createMethodCall(Service, u"/org/freedesktop/portal/desktop"_s, u"org.freedesktop.portal.Screenshot"_s,
                                                       u"Screenshot"_s);
    call << QString() << QVariantMap{{u"handle_token"_s, token}, {u"interactive"_s, false}};
    auto *watcher = new QDBusPendingCallWatcher(m_bus.asyncCall(call), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, asked = m_path](QDBusPendingCallWatcher *done) {
        done->deleteLater();
        // It may have been answered already.
        if (m_path != asked)
            return;
        const QDBusPendingReply<QDBusObjectPath> reply = *done;
        if (reply.isError()) {
            end();
            emit refused();
        } else if (reply.value().path() != m_path) {
            // Old desktops choose a name of their own.
            end();
            listen(reply.value().path());
        }
    });
}

void PortalShot::listen(const QString &path)
{
    m_path = path;
    m_bus.connect(Service, m_path, Request, u"Response"_s, this, SLOT(answer(uint, QVariantMap)));
}

void PortalShot::end()
{
    m_bus.disconnect(Service, m_path, Request, u"Response"_s, this, SLOT(answer(uint, QVariantMap)));
    m_path.clear();
}

void PortalShot::answer(uint response, const QVariantMap &results)
{
    if (m_path.isEmpty())
        return;
    end();
    const QString path = QUrl(results.value(u"uri"_s).toString()).toLocalFile();
    const QImage image = response == 0 && !path.isEmpty() ? QImage(path) : QImage();
    if (image.isNull()) {
        emit refused();
        return;
    }
    // It was made for us alone, and may show anything.
    QFile::remove(path);
    emit taken(image);
}

QList<QImage> PortalShot::split(const QImage &all, const QRect &desktop, const QList<QRect> &displays)
{
    QList<QImage> parts;
    const double across = double(all.width()) / desktop.width();
    const double down = double(all.height()) / desktop.height();
    for (const QRect &display : displays) {
        const QRect at = display.translated(-desktop.topLeft());
        parts.append(all.copy(QRectF(at.x() * across, at.y() * down, at.width() * across, at.height() * down).toRect()));
    }
    return parts;
}
