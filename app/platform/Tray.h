#pragma once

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
    void notify(const QString &title, const QString &text);

signals:
    void openChosen();
    void quitChosen();
    void notificationChosen();

private:
    std::unique_ptr<QPlatformSystemTrayIcon> m_icon;
    std::unique_ptr<QPlatformMenu> m_menu;
    bool m_unread = false;
};
