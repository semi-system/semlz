#include "AppIcon.h"

#include <QPainter>
#include <QPolygonF>

#include <initializer_list>

namespace {

const QColor Tile(0x0e, 0x15, 0x24);
constexpr QPointF Middle(965.5, 967); // of the logo, in the units it is drawn in
constexpr qreal Tall = 1310;

struct Part
{
    QRgb color;
    std::initializer_list<QPointF> corners;
};

// Two folded bands, one of which ends like a speech bubble. Where two parts meet, the one below reaches under the
// other, or the background would shine through.
const Part Parts[] = {
    {0xffffffff, {{610, 863}, {934, 1044}, {934, 1064}, {734, 1182}, {734, 1162}, {610, 1090}}},
    {0xffffffff, {{1190, 778}, {1190, 798}, {1323, 880}, {1323, 1080}, {1015, 905}, {1015, 885}}},
    {0xff0038a8, {{411, 900}, {648, 757}, {648, 1114}, {411, 980}}},
    {0xff0038a8, {{1285, 851}, {1521, 992}, {1521, 1037}, {1285, 1177}}},
    {0xffffffff, {{966, 312}, {1207, 455}, {648, 792}, {411, 935}, {411, 640}}},
    {0xffffffff, {{966, 1622}, {726, 1478}, {1285, 1142}, {1521, 1002}, {1521, 1295}}},
    {0xff0088ff, {{411, 1024}, {694, 1184}, {934, 1045}, {1012, 1088}, {1012, 1253}, {530, 1540}, {530, 1366}, {411, 1298}}},
    {0xff0088ff, {{1259, 486}, {1521, 640}, {1521, 955}, {1221, 779}, {1010, 902}, {933, 859}, {933, 678}}},
};

}

QPixmap appIconPicture(int size, bool unread)
{
    QPixmap pixmap(size, size);
    pixmap.fill(Qt::transparent);
    QPainter painter(&pixmap);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.scale(size / 64.0, size / 64.0);
    painter.setPen(Qt::NoPen);
    painter.setBrush(Tile);
    painter.drawRoundedRect(QRectF(1, 1, 62, 62), 14, 14);
    painter.save();
    painter.translate(32, 32);
    painter.scale(49 / Tall, 49 / Tall);
    painter.translate(-Middle);
    for (const Part &part : Parts) {
        painter.setBrush(QColor::fromRgba(part.color));
        painter.drawPolygon(QPolygonF(QList<QPointF>(part.corners)));
    }
    painter.restore();
    if (unread) {
        painter.setBrush(Tile);
        painter.drawEllipse(QPointF(49, 15), 14, 14);
        painter.setBrush(QColor(0xd9, 0x3a, 0x3a));
        painter.drawEllipse(QPointF(49, 15), 11, 11);
    }
    painter.end();
    return pixmap;
}

QIcon appIcon(bool unread)
{
    QIcon icon;
    for (const int size : {16, 24, 32, 48, 64, 128, 256})
        icon.addPixmap(appIconPicture(size, unread));
    return icon;
}
