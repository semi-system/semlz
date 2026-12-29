#pragma once

#include <QObject>
#include <QRect>
#include <QTimer>
#include <QVariantMap>

class QWindow;

// Where the window was, how large, and whether it filled the display, so that the next one is the same: also after the application
// was ended.
class WindowPlace : public QObject
{
    Q_OBJECT
public:
    // Kept in this file, or only as long as the application runs if there is none.
    explicit WindowPlace(const QString &file, QObject *parent = nullptr);

    // For a window that is about to be made. Empty if there was none before.
    QVariantMap properties() const;
    void follow(QWindow *window);

private:
    void look();

    QString m_file;
    QWindow *m_window = nullptr;
    QTimer m_settled;
    QRect m_frame; // while it does not fill the display
    bool m_maximized = false;
};
