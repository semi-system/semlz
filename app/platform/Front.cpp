#include "Front.h"

#include <QWindow>

#if defined(Q_OS_WIN)
#include <private/qguiapplication_p.h>
#include <qpa/qplatformintegration.h>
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
#else
    window->requestActivate();
#endif
}
