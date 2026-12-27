#include "AppIcon.h"

#include <QPainter>
#include <QPainterPath>

QIcon appIcon(bool unread)
{
    QIcon icon;
    for (const int size : {16, 24, 32, 48, 64, 128, 256}) {
        QPixmap pixmap(size, size);
        pixmap.fill(Qt::transparent);
        QPainter painter(&pixmap);
        painter.setRenderHint(QPainter::Antialiasing);
        painter.scale(size / 64.0, size / 64.0);
        painter.setPen(Qt::NoPen);
        painter.setBrush(QColor(0x1f, 0x6f, 0xd6));
        painter.drawRoundedRect(QRectF(2, 2, 60, 60), 15, 15);
        // A speech bubble with two lines in it.
        QPainterPath bubble;
        bubble.addRoundedRect(QRectF(14, 15, 36, 27), 8, 8);
        QPainterPath tail;
        tail.moveTo(21, 38);
        tail.lineTo(21, 51);
        tail.lineTo(33, 40);
        tail.closeSubpath();
        painter.setBrush(Qt::white);
        painter.drawPath(bubble.united(tail));
        painter.setBrush(QColor(0x1f, 0x6f, 0xd6));
        painter.drawRoundedRect(QRectF(21, 23, 22, 4), 2, 2);
        painter.drawRoundedRect(QRectF(21, 31, 14, 4), 2, 2);
        if (unread) {
            painter.setBrush(Qt::white);
            painter.drawEllipse(QPointF(49, 15), 14, 14);
            painter.setBrush(QColor(0xd9, 0x3a, 0x3a));
            painter.drawEllipse(QPointF(49, 15), 11, 11);
        }
        painter.end();
        icon.addPixmap(pixmap);
    }
    return icon;
}
