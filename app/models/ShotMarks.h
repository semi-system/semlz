#pragma once

#include <QColor>
#include <QImage>
#include <QList>
#include <QPolygonF>
#include <QQuickPaintedItem>

class ScreenGrab;

// What is drawn onto a shot before a part of it is used. Lies over that part, and thinks in the places of
// the whole display.
class ShotMarks : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    // What `begin` starts.
    Q_PROPERTY(Tool tool MEMBER m_tool NOTIFY toolChanged)
    Q_PROPERTY(QColor color MEMBER m_color NOTIFY colorChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    // Whose shot it is, for what is covered.
    Q_PROPERTY(ScreenGrab *grab MEMBER m_grab)
    Q_PROPERTY(int shot MEMBER m_shot)
    // Of the display.
    Q_PROPERTY(QSizeF whole MEMBER m_whole)

public:
    enum Tool { None, Pen, Frame, Arrow, Cover, Text };
    Q_ENUM(Tool)
    // Of letters, in the size of the display.
    static constexpr int LetterSize = 20;

    explicit ShotMarks(QQuickItem *parent = nullptr);

    int count() const { return int(m_marks.size()); }
    Q_INVOKABLE void begin(const QPointF &at);
    Q_INVOKABLE void drag(const QPointF &to);
    // One that is too small to be meant is forgotten.
    Q_INVOKABLE void end();
    Q_INVOKABLE void write(const QPointF &at, const QString &text);
    Q_INVOKABLE void undo();

    void paint(QPainter *painter) override;
    // Onto the shot itself, in all of its pixels.
    void drawOnto(QImage &image) const;

signals:
    void toolChanged();
    void colorChanged();
    void countChanged();

private:
    struct Mark
    {
        Tool tool = None;
        QColor color;
        QPolygonF points; // all of a line, or two corners
        QString text;
    };
    void draw(QPainter *painter, const QImage &image) const;
    static void cover(QPainter *painter, const QRectF &area, const QSizeF &whole, const QImage &image);

    Tool m_tool = None;
    QColor m_color = QColor(0xe0, 0x31, 0x31);
    QList<Mark> m_marks;
    bool m_drawing = false;
    ScreenGrab *m_grab = nullptr;
    int m_shot = 0;
    QSizeF m_whole;
};
