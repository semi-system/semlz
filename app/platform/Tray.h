#pragma once

#include <QImage>
#include <QObject>

#include <memory>

class QPlatformMenu;
class QPlatformSystemTrayIcon;

// The icon beside the clock, and notifications that belong to it. Uses the platform's own through
// Qt's platform interface, because the public class would bring all of Qt Widgets along.
class Tray : public QObject
{
    Q_OBJECT
public:
    explicit Tray(QObject *parent = nullptr);
    ~Tray() override;

    // False where the desktop has no such place.
    bool available() const;
    void setUnread(int count);
    // With the application's own picture if there is no other.
    void notify(const QString &title, const QString &text, const QImage &picture = {});

signals:
    void openChosen();
    void quitChosen();
    void notificationChosen();

private:
    std::unique_ptr<QPlatformSystemTrayIcon> m_icon;
    std::unique_ptr<QPlatformMenu> m_menu;
    bool m_unread = false;
};
