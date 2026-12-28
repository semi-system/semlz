#pragma once

#include "CoreClient.h"

#include <QQuickAsyncImageProvider>

#include <memory>

// Gives QML the engine's pictures. An address is image://media/<account>/<key>, with ?fill to fill
// the size that is asked for and radius=<pixels> for round corners.
class PictureProvider : public QQuickAsyncImageProvider
{
public:
    explicit PictureProvider(CoreClient *core);
    ~PictureProvider() override;

    // Empty if there is no address.
    static QString source(const QString &account, const QString &url);
    // The same for whoever has that name. Our own notes have a drawing, which Avatar knows as `notes`.
    static QString face(const QString &account, const QString &name, const QString &url);
    // The account and the address again. Both are empty if it is something else.
    static QPair<QString, QString> parts(const QString &source);
    // For a sticker: all of its frames side by side in one picture, for MovingSticker.
    static QString strip(const QString &account, const QString &url);

    // Called from a thread of QML's.
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override;

private:
    class Desk;
    std::shared_ptr<Desk> m_desk;
};
