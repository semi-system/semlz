#include "WindowPlace.h"

#include <QGuiApplication>
#include <QScreen>
#include <QSettings>
#include <QWindow>

using namespace Qt::StringLiterals;

WindowPlace::WindowPlace(const QString &file, QObject *parent) : QObject(parent), m_file(file)
{
    // Not at every step of a movement. A window that is being maximized also has its new size before its new state.
    m_settled.setSingleShot(true);
    m_settled.setInterval(300);
    connect(&m_settled, &QTimer::timeout, this, &WindowPlace::look);
    if (m_file.isEmpty())
        return;
    const QSettings saved(m_file, QSettings::IniFormat);
    m_frame = saved.value(u"window/place"_s).toRect();
    m_maximized = saved.value(u"window/maximized"_s).toBool();
}

QVariantMap WindowPlace::properties() const
{
    QVariantMap properties;
    if (m_frame.isValid()) {
        // The display that it was on may be gone, or smaller.
        const QPoint handle(m_frame.center().x(), m_frame.top());
        const QScreen *screen = nullptr;
        for (const QScreen *one : QGuiApplication::screens()) {
            if (one->availableGeometry().contains(handle))
                screen = one;
        }
        const QSize size = m_frame.size().boundedTo((screen ? screen : QGuiApplication::primaryScreen())->availableSize());
        properties = {{u"width"_s, size.width()}, {u"height"_s, size.height()}};
        if (screen) {
            properties[u"x"_s] = m_frame.x();
            properties[u"y"_s] = m_frame.y();
        }
    }
    if (m_maximized)
        properties[u"visibility"_s] = QWindow::Maximized;
    return properties;
}

void WindowPlace::follow(QWindow *window)
{
    m_window = window;
    const auto moved = [this] { m_settled.start(); };
    connect(window, &QWindow::xChanged, this, moved);
    connect(window, &QWindow::yChanged, this, moved);
    connect(window, &QWindow::widthChanged, this, moved);
    connect(window, &QWindow::heightChanged, this, moved);
    connect(window, &QWindow::windowStateChanged, this, moved);
    connect(window, &QWindow::visibleChanged, this, [this](bool visible) {
        if (visible)
            return;
        // The last movement may not even have been told yet.
        m_settled.stop();
        look();
    });
    connect(window, &QObject::destroyed, this, [this, window] {
        if (m_window == window)
            m_window = nullptr;
    });
}

void WindowPlace::look()
{
    if (!m_window)
        return;
    // Neither a minimized window nor a film on the whole screen is how somebody wants to find it.
    const Qt::WindowState state = m_window->windowState();
    if (state != Qt::WindowNoState && state != Qt::WindowMaximized)
        return;
    m_maximized = state == Qt::WindowMaximized;
    if (!m_maximized)
        m_frame = m_window->geometry();
    if (m_file.isEmpty())
        return;
    QSettings saved(m_file, QSettings::IniFormat);
    if (m_frame.isValid())
        saved.setValue(u"window/place"_s, m_frame);
    saved.setValue(u"window/maximized"_s, m_maximized);
}
