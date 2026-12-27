#include "ShotMarks.h"

#include "ScreenGrab.h"

#include <QGuiApplication>
#include <QPainter>
#include <QtMath>

namespace {
constexpr double Thickness = 3;
// So large that letters cannot be guessed from what is left.
constexpr double CoverBlock = 14;
}

ShotMarks::ShotMarks(QQuickItem *parent) : QQuickPaintedItem(parent)
{
    setAntialiasing(true);
    for (auto signal : {&QQuickItem::xChanged, &QQuickItem::yChanged})
        connect(this, signal, this, [this] { update(); });
}

void ShotMarks::begin(const QPointF &at)
{
    if (m_tool == None || m_tool == Text)
        return;
    m_drawing = true;
    m_marks.append({.tool = m_tool, .color = m_color, .points = m_tool == Pen ? QPolygonF{at} : QPolygonF{at, at}, .text = {}});
    emit countChanged();
}

void ShotMarks::drag(const QPointF &to)
{
    if (!m_drawing)
        return;
    QPolygonF &points = m_marks.last().points;
    if (m_marks.last().tool == Pen)
        points.append(to);
    else
        points.last() = to;
    update();
}

void ShotMarks::end()
{
    if (!m_drawing)
        return;
    m_drawing = false;
    const QRectF area = m_marks.constLast().points.boundingRect();
    if (area.width() < 4 && area.height() < 4)
        undo();
}

void ShotMarks::write(const QPointF &at, const QString &text)
{
    if (text.trimmed().isEmpty())
        return;
    m_marks.append({.tool = Text, .color = m_color, .points = {at}, .text = text});
    emit countChanged();
    update();
}

void ShotMarks::undo()
{
    if (m_marks.isEmpty())
        return;
    m_drawing = false;
    m_marks.removeLast();
    emit countChanged();
    update();
}

void ShotMarks::paint(QPainter *painter)
{
    painter->translate(-x(), -y());
    draw(painter, m_grab ? m_grab->image(m_shot) : QImage());
}

void ShotMarks::drawOnto(QImage &image) const
{
    if (m_marks.isEmpty() || m_whole.isEmpty())
        return;
    const QImage before = image;
    const double ratio = image.devicePixelRatio();
    image.setDevicePixelRatio(1);
    {
        QPainter painter(&image);
        painter.scale(image.width() / m_whole.width(), image.height() / m_whole.height());
        draw(&painter, before);
    }
    image.setDevicePixelRatio(ratio);
}

void ShotMarks::draw(QPainter *painter, const QImage &image) const
{
    painter->setRenderHint(QPainter::Antialiasing);
    // Below everything else, so that what points at something covered can be seen.
    for (const Mark &mark : m_marks) {
        if (mark.tool == Cover)
            cover(painter, QRectF(mark.points.first(), mark.points.last()).normalized(), m_whole, image);
    }
    for (const Mark &mark : m_marks) {
        painter->setPen(QPen(mark.color, Thickness, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        painter->setBrush(Qt::NoBrush);
        const QPointF from = mark.points.first();
        const QPointF to = mark.points.last();
        switch (mark.tool) {
        case Pen:
            painter->drawPolyline(mark.points);
            break;
        case Frame:
            painter->drawRect(QRectF(from, to).normalized());
            break;
        case Arrow: {
            const double angle = std::atan2(to.y() - from.y(), to.x() - from.x());
            const double length = std::min(16.0, QLineF(from, to).length());
            const auto side = [&](double turn) {
                return to - QPointF(std::cos(angle + turn), std::sin(angle + turn)) * length;
            };
            painter->drawLine(from, to);
            painter->drawPolyline(QPolygonF{side(qDegreesToRadians(30.0)), to, side(-qDegreesToRadians(30.0))});
            break;
        }
        case Text: {
            QFont font = QGuiApplication::font();
            font.setPixelSize(LetterSize);
            font.setWeight(QFont::DemiBold);
            painter->setFont(font);
            painter->drawText(QRectF(from, QSizeF(m_whole.width(), m_whole.height())), Qt::AlignLeft | Qt::AlignTop, mark.text);
            break;
        }
        case Cover:
        case None:
            break;
        }
    }
}

// Leaves one colour for each block. The blocks are those of the display, so that they do not move while
// the area grows.
void ShotMarks::cover(QPainter *painter, const QRectF &area, const QSizeF &whole, const QImage &image)
{
    if (whole.isEmpty() || image.isNull())
        return;
    const double across = image.width() / whole.width();
    const double down = image.height() / whole.height();
    const QRectF inside = area & QRectF(QPointF(), whole);
    for (int row = qFloor(inside.top() / CoverBlock); row * CoverBlock < inside.bottom(); ++row) {
        for (int column = qFloor(inside.left() / CoverBlock); column * CoverBlock < inside.right(); ++column) {
            const QRectF block(column * CoverBlock, row * CoverBlock, CoverBlock, CoverBlock);
            const QRect pixels = QRectF(block.x() * across, block.y() * down, CoverBlock * across, CoverBlock * down).toAlignedRect() & image.rect();
            // A few places say enough.
            int red = 0, green = 0, blue = 0, seen = 0;
            for (int y = pixels.top(); y <= pixels.bottom(); y += 3) {
                for (int x = pixels.left(); x <= pixels.right(); x += 3, ++seen) {
                    const QRgb pixel = image.pixel(x, y);
                    red += qRed(pixel);
                    green += qGreen(pixel);
                    blue += qBlue(pixel);
                }
            }
            if (seen)
                painter->fillRect(block & inside, QColor(red / seen, green / seen, blue / seen));
        }
    }
}
