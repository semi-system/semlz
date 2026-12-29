#pragma once

#include "MessageModel.h"

#include <QQuickItem>

class QQuickWindow;

// Shows a film or a moving picture. It fetches it, plays it, and gives everything back when it goes.
class FilmView : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages MEMBER m_messages NOTIFY sourceChanged REQUIRED)
    Q_PROPERTY(QString url MEMBER m_url NOTIFY sourceChanged REQUIRED)
    // A moving picture: it is not heard, and starts again at the end.
    Q_PROPERTY(bool loops MEMBER m_loops NOTIFY sourceChanged)
    // 1 is as it was filmed.
    Q_PROPERTY(double speed MEMBER m_speed WRITE setSpeed NOTIFY changed)
    // Not heard, but everything else goes on.
    Q_PROPERTY(bool silent MEMBER m_silent WRITE setSilent NOTIFY changed)
    Q_PROPERTY(bool loading READ loading NOTIFY changed)
    // From 0 to 1, or -1 if unknown.
    Q_PROPERTY(double progress READ progress NOTIFY changed)
    Q_PROPERTY(bool failed READ failed NOTIFY changed)
    Q_PROPERTY(bool playing READ playing NOTIFY changed)
    // It would go on, but what comes next is still on its way.
    Q_PROPERTY(bool waiting READ waiting NOTIFY changed)
    // From 0 to 1.
    Q_PROPERTY(double place READ place NOTIFY changed)
    Q_PROPERTY(QString time READ time NOTIFY changed)
    Q_PROPERTY(QString length READ length NOTIFY changed)
    // As it is to be seen, after turning. Empty until it is there.
    Q_PROPERTY(QSize size READ size NOTIFY changed)
    // How far this item has to be turned for that.
    Q_PROPERTY(int degrees READ degrees NOTIFY changed)

public:
    explicit FilmView(QQuickItem *parent = nullptr);
    ~FilmView() override;

    bool loading() const { return m_loading; }
    double progress() const { return m_progress; }
    bool failed() const { return m_failed; }
    bool playing() const { return m_state.playing; }
    bool waiting() const { return m_state.waiting; }
    double place() const { return m_state.duration ? double(m_state.position) / m_state.duration : 0; }
    QString time() const;
    QString length() const;
    QSize size() const { return m_state.size; }
    int degrees() const { return m_state.turns * 90; }

    void setSpeed(double speed);
    void setSilent(bool silent);
    Q_INVOKABLE void toggle();
    Q_INVOKABLE void seek(double place);
    // By so many seconds, also backwards.
    Q_INVOKABLE void skip(int seconds);

signals:
    void sourceChanged();
    void changed();

protected:
    void componentComplete() override;
    void itemChange(ItemChange change, const ItemChangeData &data) override;
    QSGNode *updatePaintNode(QSGNode *node, UpdatePaintNodeData *) override;

private:
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }
    void look();

    QPointer<MessageModel> m_messages;
    QString m_url;
    bool m_loops = false;
    double m_speed = 1;
    bool m_silent = false;
    quint64 m_film = 0;
    bool m_loading = false;
    bool m_failed = false;
    double m_progress = -1;
    // The next picture is looked for even though it stands still.
    bool m_moved = false;
    FilmState m_state;
    QImage m_picture;
    bool m_isNew = false;
    QMetaObject::Connection m_frames;
};
