#include "FilmView.h"

#include "ContentText.h"

#include <QQuickWindow>
#include <QSGSimpleTextureNode>
#include <QSGTexture>

FilmView::FilmView(QQuickItem *parent) : QQuickItem(parent)
{
    setFlag(ItemHasContents);
}

FilmView::~FilmView()
{
    if (core() && m_film)
        core()->closeFilm(m_film);
}

void FilmView::componentComplete()
{
    QQuickItem::componentComplete();
    if (!core() || m_url.isEmpty())
        return;
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request != m_film || !m_loading)
            return;
        m_loading = false;
        m_failed = errorCode || !core()->showFilm(m_film);
        m_moved = !m_failed;
        if (!m_failed) {
            // Whatever was chosen while it was still on its way.
            core()->setFilmSpeed(m_film, m_speed);
            core()->silenceFilm(m_film, m_silent);
            core()->playFilm(m_film);
        }
        emit changed();
        look();
    });
    connect(core(), &CoreClient::progressed, this, [this](quint64 request) {
        if (request == m_film && m_loading) {
            m_progress = core()->progress(m_film);
            emit changed();
        }
    });
    m_loading = true;
    m_film = core()->openFilm(m_messages->account(), m_url, m_loops);
    emit changed();
}

void FilmView::itemChange(ItemChange change, const ItemChangeData &data)
{
    if (change == ItemSceneChange) {
        disconnect(m_frames);
        // Once for each picture that the display shows, and only while the window shows any.
        if (data.window)
            m_frames = connect(data.window, &QQuickWindow::afterAnimating, this, &FilmView::look);
    }
    QQuickItem::itemChange(change, data);
}

void FilmView::look()
{
    if (!core() || !m_film || m_loading || m_failed || (!m_state.playing && !m_moved))
        return;
    const FilmState state = core()->filmState(m_film);
    const QImage picture = core()->takeFilmPicture(m_film);
    if (!picture.isNull()) {
        m_picture = picture;
        m_isNew = true;
        m_moved = false;
        update();
    }
    const bool ended = m_state.playing && !state.playing;
    const bool isOther = state.playing != m_state.playing || state.waiting != m_state.waiting || state.size != m_state.size
        || state.position / 100 != m_state.position / 100;
    m_state = state;
    if (ended && m_loops) {
        core()->playFilm(m_film);
        m_state.playing = true;
    }
    if (isOther)
        emit changed();
    // Asks for the next one.
    if ((m_state.playing || m_moved) && window())
        window()->update();
}

QSGNode *FilmView::updatePaintNode(QSGNode *old, UpdatePaintNodeData *)
{
    auto *node = static_cast<QSGSimpleTextureNode *>(old);
    if (m_picture.isNull()) {
        delete node;
        return nullptr;
    }
    if (!node) {
        node = new QSGSimpleTextureNode;
        node->setOwnsTexture(true);
        node->setFiltering(QSGTexture::Linear);
        m_isNew = true;
    }
    if (m_isNew) {
        // The node frees the one before.
        node->setTexture(window()->createTextureFromImage(m_picture, QQuickWindow::TextureIsOpaque));
        m_isNew = false;
    }
    node->setRect(boundingRect());
    return node;
}

QString FilmView::time() const
{
    return durationText(m_state.position / 1000 * 1000);
}

QString FilmView::length() const
{
    return durationText(m_state.duration);
}

void FilmView::setSpeed(double speed)
{
    m_speed = speed;
    if (core() && m_film && !m_loading && !m_failed)
        core()->setFilmSpeed(m_film, speed);
    emit changed();
}

void FilmView::setSilent(bool silent)
{
    m_silent = silent;
    if (core() && m_film && !m_loading && !m_failed)
        core()->silenceFilm(m_film, silent);
    emit changed();
}

void FilmView::toggle()
{
    if (!core() || !m_film || m_loading || m_failed)
        return;
    if (m_state.playing)
        core()->pauseFilm(m_film);
    else
        core()->playFilm(m_film);
    m_moved = true;
    look();
}

void FilmView::seek(double place)
{
    if (!core() || !m_state.duration)
        return;
    core()->seekFilm(m_film, quint32(qBound(0.0, place, 1.0) * m_state.duration));
    m_moved = true;
    m_state.position = 0;
    look();
}

void FilmView::skip(int seconds)
{
    if (m_state.duration)
        seek((double(m_state.position) + seconds * 1000.0) / m_state.duration);
}
