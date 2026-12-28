#include "PdfPage.h"

#include <QPainter>
#include <QQuickWindow>

PdfPage::PdfPage(QQuickItem *parent)
    : QQuickPaintedItem(parent)
{
    // While the size changes, every step makes another one.
    m_pause.setSingleShot(true);
    m_pause.setInterval(90);
    connect(&m_pause, &QTimer::timeout, this, &PdfPage::ask);
    connect(this, &PdfPage::pageChanged, this, [this] {
        m_picture = {};
        emit drawnChanged();
        update();
        ask();
    });
}

PdfPage::~PdfPage()
{
    if (m_reader)
        m_reader->pages().forget(m_page);
}

void PdfPage::setReader(PdfReader *reader)
{
    if (reader == m_reader)
        return;
    m_reader = reader;
    emit readerChanged();
    if (!reader)
        return;
    connect(&reader->pages(), &PdfPages::drawn, this, [this](int page, const QImage &picture) {
        if (page != m_page || picture.isNull())
            return;
        m_picture = picture;
        emit drawnChanged();
        update();
    });
    ask();
}

void PdfPage::geometryChange(const QRectF &fresh, const QRectF &old)
{
    QQuickPaintedItem::geometryChange(fresh, old);
    if (fresh.width() != old.width())
        m_picture.isNull() ? ask() : m_pause.start();
}

void PdfPage::ask()
{
    const double sharp = window() ? window()->effectiveDevicePixelRatio() : 1;
    const int wanted = qRound(width() * sharp);
    if (m_reader && m_page >= 0 && wanted > 0 && m_picture.width() != wanted)
        m_reader->pages().draw(m_page, wanted);
}

void PdfPage::paint(QPainter *painter)
{
    if (m_picture.isNull())
        return;
    painter->setRenderHint(QPainter::SmoothPixmapTransform, m_picture.width() != qRound(width() * painter->device()->devicePixelRatio()));
    painter->drawImage(QRectF(0, 0, width(), height()), m_picture);
}
