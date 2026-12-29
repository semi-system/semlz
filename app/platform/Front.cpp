#include "Front.h"

#include <QWindow>

#if defined(Q_OS_WIN)
#include <private/qguiapplication_p.h>
#include <qpa/qplatformintegration.h>
#include <qt_windows.h>
#endif

void bringToFront(QWindow *window)
{
    window->setWindowStates(window->windowStates() & ~Qt::WindowMinimized);
    window->setVisible(true);
    window->raise();
#if defined(Q_OS_WIN)
    using Windows = QNativeInterface::Private::QWindowsApplication;
    auto *system = dynamic_cast<Windows *>(QGuiApplicationPrivate::platformIntegration());
    if (system)
        system->setWindowActivationBehavior(Windows::AlwaysActivateWindow);
    window->requestActivate();
    if (system)
        system->setWindowActivationBehavior(Windows::DefaultActivateWindow);
    // After a click on a notification, that has the keyboard and gives it to nobody (tried on 2026-12-29). But a window can
    // still be laid over the others.
    const HWND own = system ? reinterpret_cast<HWND>(window->winId()) : nullptr;
    if (own && GetForegroundWindow() != own) {
        for (const HWND place : {HWND_TOPMOST, HWND_NOTOPMOST})
            SetWindowPos(own, place, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
#else
    window->requestActivate();
#endif
}
