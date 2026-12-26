#include "FramePacing.h"

#include <QByteArray>
#include <QtGlobal>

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
