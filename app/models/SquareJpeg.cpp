#include "SquareJpeg.h"

#include <QBuffer>
#include <QImageReader>
#include <QPainter>

QByteArray squareJpeg(const QString &path)
{
    QImageReader reader(path);
    reader.setAutoTransform(true);
    // Large pictures are read smaller, which is faster.
    const QSize size = reader.size();
    if (size.isValid() && qMin(size.width(), size.height()) > SquareSide)
        reader.setScaledSize(size.scaled(SquareSide, SquareSide, Qt::KeepAspectRatioByExpanding));
    const QImage whole = reader.read();
    if (whole.isNull())
        return {};
    const int side = qMin(whole.width(), whole.height());
    const QImage middle = whole.copy((whole.width() - side) / 2, (whole.height() - side) / 2, side, side);
    // JPEG has no transparency, which would become black.
    QImage picture(SquareSide, SquareSide, QImage::Format_RGB32);
    picture.fill(Qt::white);
    QPainter painter(&picture);
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    painter.drawImage(picture.rect(), middle);
    painter.end();
    QByteArray jpeg;
    QBuffer buffer(&jpeg);
    picture.save(&buffer, "JPEG", 90);
    return jpeg;
}
