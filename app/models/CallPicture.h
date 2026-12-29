#pragma once

#include "CoreClient.h"

#include <QImage>
#include <QPointer>
#include <QQuickItem>

class CallController;

// Shows one side of a call, one picture after the other, as large as this item.
class CallPicture : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(CallController *call READ call WRITE setCall NOTIFY callChanged REQUIRED)
    // Ourselves instead, as in a mirror.
    Q_PROPERTY(bool own MEMBER m_own NOTIFY callChanged)
    // Somebody in the call of a group instead, by the number in `CallController::partners`.
    Q_PROPERTY(quint32 partner MEMBER m_partner NOTIFY callChanged)

public:
    explicit CallPicture(QQuickItem *parent = nullptr);

    CallController *call() const;
    void setCall(CallController *call);

signals:
    void callChanged();

protected:
    void itemChange(ItemChange change, const ItemChangeData &data) override;
    QSGNode *updatePaintNode(QSGNode *node, UpdatePaintNodeData *) override;

private:
    void look();
    bool isThere() const;

    QPointer<CallController> m_call;
    bool m_own = false;
    quint32 m_partner = 0;
    QImage m_picture;
    bool m_isNew = false;
    QMetaObject::Connection m_frames;
};
