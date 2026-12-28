#include "PictureProvider.h"

#include "ContentText.h"
#include "FaceSheet.h"

#include <QHash>
#include <QPointer>
#include <QUrlQuery>

#include <algorithm>
#include <atomic>
#include <functional>

using namespace Qt::StringLiterals;

namespace {

class Response;

} // namespace

// Talks to the engine, on the thread of the interface.
class PictureProvider::Desk : public QObject
{
public:
    explicit Desk(CoreClient *core);
    void start(Response *response);
    // By number, because the response may be gone by now.
    void giveUp(quint64 number);

private:
    void finish(quint64 request, bool success);

    QPointer<CoreClient> m_core;
    QHash<quint64, Response *> m_waiting;
};

namespace {

// QML deletes it after `finished`, which therefore comes exactly once, also after `cancel`.
class Response : public QQuickImageResponse
{
public:
    // Set before the desk hears of it.
    quint64 number;
    QString account;
    QString url;
    CoreClient::Frame frame;
    std::function<void()> giveUp;
    // Set before `finished`.
    QImage image;
    QString error;

    QQuickTextureFactory *textureFactory() const override
    {
        return QQuickTextureFactory::textureFactoryForImage(image);
    }
    QString errorString() const override { return error; }
    void cancel() override { giveUp(); }
};

} // namespace

PictureProvider::Desk::Desk(CoreClient *core) : m_core(core)
{
    connect(core, &CoreClient::commandDone, this,
            [this](quint64 request, int errorCode) { finish(request, errorCode == 0); });
}

void PictureProvider::Desk::start(Response *response)
{
    if (!m_core) {
        response->error = u"closed"_s;
        emit response->finished();
        return;
    }
    m_waiting.insert(m_core->loadPicture(response->account, response->url, response->frame), response);
}

void PictureProvider::Desk::giveUp(quint64 number)
{
    const auto same = [&](const Response *response) { return response->number == number; };
    const auto found = std::find_if(m_waiting.cbegin(), m_waiting.cend(), same);
    if (found == m_waiting.cend())
        return; // It has just finished.
    const quint64 request = found.key();
    Response *response = m_waiting.take(request);
    if (m_core)
        m_core->cancel(request);
    emit response->finished();
}

void PictureProvider::Desk::finish(quint64 request, bool success)
{
    Response *response = m_waiting.take(request);
    if (!response)
        return;
    if (success)
        response->image = m_core->takePicture(request);
    if (response->image.isNull())
        response->error = u"no picture"_s;
    emit response->finished();
}

PictureProvider::PictureProvider(CoreClient *core)
    : m_desk(new Desk(core), [](Desk *desk) { desk->deleteLater(); })
{
}

PictureProvider::~PictureProvider() = default;

QString PictureProvider::source(const QString &account, const QString &url)
{
    if (url.isEmpty())
        return {};
    const QByteArray key = url.toUtf8().toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals);
    return u"image://media/"_s + account + u'/' + QString::fromLatin1(key);
}

QString PictureProvider::face(const QString &account, const QString &name, const QString &url)
{
    return isOwnNotes(name) ? u"notes"_s : source(account, url);
}

QPair<QString, QString> PictureProvider::parts(const QString &source)
{
    static const QString begin = u"image://media/"_s;
    if (!source.startsWith(begin))
        return {};
    const QStringList parts = source.sliced(begin.size()).section(u'?', 0, 0).split(u'/');
    return {parts.value(0), QString::fromUtf8(QByteArray::fromBase64(parts.value(1).toLatin1(), QByteArray::Base64UrlEncoding))};
}

QString PictureProvider::strip(const QString &account, const QString &url)
{
    // The service has both under the same number.
    QString frames = url;
    frames.replace(u"/emoticon/sticker/webpc?"_s, u"/emoticon/sprite?"_s);
    return frames == url ? QString() : source(account, frames);
}

QQuickImageResponse *PictureProvider::requestImageResponse(const QString &id, const QSize &requestedSize)
{
    const QUrlQuery options(id.section(u'?', 1));
    auto *response = new Response;
    if (id.startsWith(u"faces/")) {
        response->giveUp = [] {};
        response->image = FaceSheet::instance().cut(id.sliced(6), requestedSize);
        if (response->image.isNull())
            response->error = u"no picture"_s;
        // Nobody listens before this has returned.
        QMetaObject::invokeMethod(response, &QQuickImageResponse::finished, Qt::QueuedConnection);
        return response;
    }
    std::tie(response->account, response->url) = parts(u"image://media/"_s + id);
    response->frame = {.size = requestedSize,
                       .fill = options.hasQueryItem(u"fill"_s),
                       .radius = options.queryItemValue(u"radius"_s).toInt()};
    static std::atomic<quint64> numbers;
    response->number = ++numbers;
    response->giveUp = [desk = m_desk, number = response->number] {
        QMetaObject::invokeMethod(desk.get(), [desk, number] { desk->giveUp(number); });
    };
    QMetaObject::invokeMethod(m_desk.get(), [desk = m_desk, response] { desk->start(response); });
    return response;
}
