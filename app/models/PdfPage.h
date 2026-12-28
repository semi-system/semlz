#pragma once

#include "PdfReader.h"

#include <QQuickPaintedItem>

// One page of a PDF, drawn as sharp as it is shown.
class PdfPage : public QQuickPaintedItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(PdfReader *reader READ reader WRITE setReader NOTIFY readerChanged REQUIRED)
    Q_PROPERTY(int page MEMBER m_page NOTIFY pageChanged REQUIRED)
    Q_PROPERTY(bool drawn READ drawn NOTIFY drawnChanged)

public:
    explicit PdfPage(QQuickItem *parent = nullptr);
    ~PdfPage() override;

    PdfReader *reader() const { return m_reader; }
    void setReader(PdfReader *reader);
    bool drawn() const { return !m_picture.isNull(); }
    void paint(QPainter *painter) override;

signals:
    void readerChanged();
    void pageChanged();
    void drawnChanged();

protected:
    void geometryChange(const QRectF &fresh, const QRectF &old) override;

private:
    void ask();

    QPointer<PdfReader> m_reader;
    int m_page = -1;
    QImage m_picture;
    QTimer m_pause;
};
