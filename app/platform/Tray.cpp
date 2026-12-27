#include "Tray.h"

#include "AppIcon.h"

#include <QGuiApplication>

#include <private/qguiapplication_p.h>
#include <qpa/qplatformmenu.h>
#include <qpa/qplatformsystemtrayicon.h>
#include <qpa/qplatformtheme.h>

using namespace Qt::StringLiterals;

Tray::Tray(QObject *parent) : QObject(parent)
{
    if (QPlatformTheme *theme = QGuiApplicationPrivate::platformTheme())
        m_icon.reset(theme->createPlatformSystemTrayIcon());
    if (!m_icon)
        return;
    m_icon->init();
    m_icon->updateIcon(appIcon());
    m_icon->updateToolTip(QGuiApplication::applicationDisplayName());
    m_menu.reset(m_icon->createMenu());
    if (m_menu) {
        const auto add = [this](const QString &text, auto signal) {
            QPlatformMenuItem *item = m_menu->createMenuItem();
            if (!item)
                return;
            item->setParent(m_menu.get());
            item->setText(text);
            item->setEnabled(true);
            item->setVisible(true);
            connect(item, &QPlatformMenuItem::activated, this, signal);
            m_menu->insertMenuItem(item, nullptr);
            m_menu->syncMenuItem(item);
        };
        add(u"Mở "_s + QGuiApplication::applicationDisplayName(), &Tray::openChosen);
        add(u"Thoát"_s, &Tray::quitChosen);
        m_icon->updateMenu(m_menu.get());
    }
    connect(m_icon.get(), &QPlatformSystemTrayIcon::activated, this,
            [this](QPlatformSystemTrayIcon::ActivationReason reason) {
                if (reason == QPlatformSystemTrayIcon::Trigger || reason == QPlatformSystemTrayIcon::DoubleClick)
                    emit openChosen();
            });
    connect(m_icon.get(), &QPlatformSystemTrayIcon::messageClicked, this, &Tray::notificationChosen);
}

Tray::~Tray()
{
    if (m_icon)
        m_icon->cleanup();
}

bool Tray::available() const
{
    return m_icon && m_icon->isSystemTrayAvailable();
}

void Tray::setUnread(int count)
{
    if (!m_icon)
        return;
    if (const bool unread = count > 0; unread != m_unread) {
        m_unread = unread;
        m_icon->updateIcon(appIcon(unread));
    }
    const QString name = QGuiApplication::applicationDisplayName();
    m_icon->updateToolTip(count > 0 ? name + u" · "_s + QString::number(count) + u" tin chưa đọc"_s : name);
}

void Tray::notify(const QString &title, const QString &text)
{
    if (m_icon && m_icon->supportsMessages())
        m_icon->showMessage(title, text, appIcon(), QPlatformSystemTrayIcon::NoIcon, 6000);
}
