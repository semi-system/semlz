#include "CallPicture.h"

#include "CallController.h"

#include <QQuickWindow>
#include <QSGSimpleTextureNode>
#include <QSGTexture>

CallPicture::CallPicture(QQuickItem *parent) : QQuickItem(parent)
{
    setFlag(ItemHasContents);
}

CallController *CallPicture::call() const
{
    return m_call;
}

void CallPicture::setCall(CallController *call)
{
    if (call == m_call)
        return;
    if (m_call)
        disconnect(m_call, nullptr, this, nullptr);
    m_call = call;
    if (call) {
        // The first look. After that, each asks for the next.
        connect(call, &CallController::changed, this, [this] {
            if (window() && isThere())
                window()->update();
        });
    }
    emit callChanged();
}

void CallPicture::itemChange(ItemChange change, const ItemChangeData &data)
{
    if (change == ItemSceneChange) {
        disconnect(m_frames);
        // Once for each picture that the display shows, and only while the window shows any.
        if (data.window) {
            m_frames = connect(data.window, &QQuickWindow::afterAnimating, this, &CallPicture::look);
            data.window->update();
        }
    }
    QQuickItem::itemChange(change, data);
}

bool CallPicture::isThere() const
{
    return m_call && !(m_own ? m_call->ownSight() : m_partner ? m_call->sightOf(m_partner) : m_call->sight()).isEmpty();
}

void CallPicture::look()
{
    if (!isVisible() || !isThere())
        return;
    const QImage picture = m_call->takePicture(m_own, m_partner);
    if (!picture.isNull()) {
        m_picture = picture;
        m_isNew = true;
        update();
    }
    // Asks for the next one.
    window()->update();
}

QSGNode *CallPicture::updatePaintNode(QSGNode *old, UpdatePaintNodeData *)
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
    node->setTextureCoordinatesTransform(m_own ? QSGSimpleTextureNode::MirrorHorizontally : QSGSimpleTextureNode::NoTransform);
    node->setRect(boundingRect());
    return node;
}
