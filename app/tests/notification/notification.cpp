// notification minimized|hidden : shows a notification, and ends with 0 if a click on it lays its window over all others.
// notification other : the program that somebody uses meanwhile.
#include "Front.h"

#include <QGuiApplication>
#include <QIcon>
#include <QPixmap>
#include <QRasterWindow>
#include <QTimer>

#include <private/qguiapplication_p.h>
#include <qpa/qplatformsystemtrayicon.h>
#include <qpa/qplatformtheme.h>
#include <qt_windows.h>

#include <memory>

int main(int argc, char **argv)
{
    QGuiApplication app(argc, argv);
    app.setQuitOnLastWindowClosed(false);
    const QString state = app.arguments().value(1);
    QRasterWindow window;
    window.setGeometry(100, 100, 500, 300);
    window.show();
    window.requestActivate();
    if (state == u"other")
        return app.exec();

    const std::unique_ptr<QPlatformSystemTrayIcon> icon(QGuiApplicationPrivate::platformTheme()->createPlatformSystemTrayIcon());
    QPixmap picture(64, 64);
    picture.fill(Qt::blue);
    icon->init();
    icon->updateIcon(QIcon(picture));
    QTimer::singleShot(1500, &app, [&] { state == u"hidden" ? window.setVisible(false) : window.showMinimized(); });
    QTimer::singleShot(6000, &app, [&] { icon->showMessage(QStringLiteral("Title"), QStringLiteral("Words"), QIcon(picture), QPlatformSystemTrayIcon::NoIcon, 6000); });
    QObject::connect(icon.get(), &QPlatformSystemTrayIcon::messageClicked, &app, [&] {
        bringToFront(&window);
        QTimer::singleShot(1000, &app, [&] {
            const HWND own = reinterpret_cast<HWND>(window.winId());
            RECT place;
            GetWindowRect(own, &place);
            const POINT middle{(place.left + place.right) / 2, (place.top + place.bottom) / 2};
            app.exit(IsWindowVisible(own) && !IsIconic(own) && GetAncestor(WindowFromPoint(middle), GA_ROOT) == own ? 0 : 1);
        });
    });
    QTimer::singleShot(14000, &app, [&] { app.exit(2); }); // Nobody clicked.
    const int result = app.exec();
    icon->cleanup();
    return result;
}
