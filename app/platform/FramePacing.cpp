#include "FramePacing.h"

#include <QByteArray>
#include <QGuiApplication>
#include <QPlatformSurfaceEvent>
#include <QQuickWindow>
#include <QScreen>

#include <algorithm>
#include <chrono>
#include <memory>
#include <thread>

#if defined(Q_OS_WIN)
#include <qt_windows.h>
#include <private/qdxgivsyncservice_p.h>
#ifndef CREATE_WAITABLE_TIMER_HIGH_RESOLUTION
#define CREATE_WAITABLE_TIMER_HIGH_RESOLUTION 0x00000002
#endif
#endif

namespace {

void setDefault(const char *name, const char *value)
{
    if (!qEnvironmentVariableIsSet(name))
        qputenv(name, value);
}

using Clock = std::chrono::steady_clock;

struct Pace
{
    double ceiling = 0;
    Clock::time_point next;
#if defined(Q_OS_WIN)
    // An ordinary wait on Windows may last 15 ms too long, which is a whole frame.
    HANDLE timer = CreateWaitableTimerExW(nullptr, nullptr, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
    ~Pace()
    {
        if (timer)
            CloseHandle(timer);
    }
#endif

    void wait()
    {
#if defined(Q_OS_WIN)
        LARGE_INTEGER due;
        due.QuadPart = -std::chrono::duration_cast<std::chrono::nanoseconds>(next - Clock::now()).count() / 100;
        if (due.QuadPart >= 0)
            return;
        if (timer && SetWaitableTimer(timer, &due, 0, nullptr, nullptr, FALSE)) {
            WaitForSingleObject(timer, 1000);
            return;
        }
#endif
        std::this_thread::sleep_until(next);
    }
};

// Qt asks for each frame on the vertical blank of the window's own display, which is the pace we want, but since 6.12
// not for windows without a swap interval. Ours have none, because waiting again when presenting ties the window to
// the primary display instead: 60 frames per second on a 120 Hz screen next to a 60 Hz one. The desktop compositor
// still prevents tearing. Qt looks at the interval only while it takes the window in.
void keepTime([[maybe_unused]] QQuickWindow *window)
{
#if defined(Q_OS_WIN)
    QDxgiVSyncService *displays = QDxgiVSyncService::instance();
    if (displays->supportsWindow(window))
        return;
    const QSurfaceFormat own = window->requestedFormat();
    QSurfaceFormat timed = own;
    timed.setSwapInterval(1);
    window->setFormat(timed);
    displays->registerWindow(window);
    window->setFormat(own);
#endif
}

void limitFrameRate(QQuickWindow *window, const std::function<int()> &chosen)
{
    const auto pace = std::make_shared<Pace>();
    // Everything else stands still at this moment, so the window can be asked from the thread that draws.
    QObject::connect(window, &QQuickWindow::beforeSynchronizing, window, [window, pace, chosen] {
        pace->ceiling = frameCeiling(chosen(), window->screen() ? window->screen()->refreshRate() : 0);
        if (pace->ceiling > 0)
            keepTime(window);
    }, Qt::DirectConnection);
    QObject::connect(window, &QQuickWindow::afterFrameEnd, window, [pace] {
        if (pace->ceiling <= 0)
            return;
        const auto now = Clock::now();
        const auto step = std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(1.0 / pace->ceiling));
        if (pace->next > now)
            pace->wait();
        // After a pause it starts anew instead of catching up.
        pace->next = std::max(pace->next, now - step) + step;
    }, Qt::DirectConnection);
}

class Pacer : public QObject
{
public:
    Pacer(QObject *parent, std::function<int()> chosen) : QObject(parent), m_chosen(std::move(chosen)) {}

    bool eventFilter(QObject *object, QEvent *event) override
    {
        if (event->type() != QEvent::PlatformSurface)
            return false;
        auto *window = qobject_cast<QQuickWindow *>(object);
        if (!window)
            return false;
        const bool created = static_cast<QPlatformSurfaceEvent *>(event)->surfaceEventType() == QPlatformSurfaceEvent::SurfaceCreated;
        if (created && !window->property("isPaced").toBool()) {
            window->setProperty("isPaced", true);
            limitFrameRate(window, m_chosen);
        }
        return false;
    }

private:
    std::function<int()> m_chosen;
};

} // namespace

void followDisplayRefreshRate()
{
#if defined(Q_OS_WIN)
    setDefault("QSG_NO_VSYNC", "1"); // See keepTime.
    // Without that wait Qt would drive animations from a 16 ms timer, so they are driven by
    // elapsed time.
    setDefault("QSG_USE_SIMPLE_ANIMATION_DRIVER", "1");
#endif
}

void drawWithoutLimit()
{
    setDefault("QSG_NO_VSYNC", "1");
    setDefault("QSG_USE_SIMPLE_ANIMATION_DRIVER", "1");
    setDefault("QT_QPA_UPDATE_IDLE_TIME", "0");
}

void paceWindows(std::function<int()> chosen)
{
    qApp->installEventFilter(new Pacer(qApp, std::move(chosen)));
}
