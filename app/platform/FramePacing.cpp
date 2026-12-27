#include "FramePacing.h"

#include <QByteArray>
#include <QQuickWindow>
#include <QtGlobal>

#include <algorithm>
#include <chrono>
#include <memory>
#include <thread>

void followDisplayRefreshRate()
{
#if defined(Q_OS_WIN)
    // Qt asks for each frame on the vertical blank of the window's own display, which is the
    // pace we want. Waiting again when presenting ties the window to the primary display
    // instead: 60 frames per second on a 120 Hz screen next to a 60 Hz one. The desktop
    // compositor still prevents tearing. Without that second wait Qt would drive animations
    // from a 16 ms timer, so they are driven by elapsed time.
    const auto setDefault = [](const char *name) {
        if (!qEnvironmentVariableIsSet(name))
            qputenv(name, "1");
    };
    setDefault("QSG_NO_VSYNC");
    setDefault("QSG_USE_SIMPLE_ANIMATION_DRIVER");
#endif
}

void limitFrameRate(QQuickWindow *window, std::function<int()> framesPerSecond)
{
    using Clock = std::chrono::steady_clock;
    auto next = std::make_shared<Clock::time_point>();
    // On the thread that draws, so that the rest of the application never waits.
    QObject::connect(window, &QQuickWindow::afterFrameEnd, window, [next, framesPerSecond] {
        const int limit = framesPerSecond();
        if (limit <= 0)
            return;
        const auto now = Clock::now();
        const auto step = std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(1.0 / limit));
        if (*next > now)
            std::this_thread::sleep_until(*next);
        // After a pause it starts anew instead of catching up.
        *next = std::max(*next, now - step) + step;
    }, Qt::DirectConnection);
}
