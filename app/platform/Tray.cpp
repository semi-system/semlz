#include "Tray.h"

#include "AppIcon.h"
#include "Language.h"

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
        const auto add = [this](const QString &key, auto signal) {
            QPlatformMenuItem *item = m_menu->createMenuItem();
            if (!item)
                return;
            item->setParent(m_menu.get());
            item->setText(words(key));
            item->setEnabled(true);
            item->setVisible(true);
            connect(item, &QPlatformMenuItem::activated, this, signal);
            m_menu->insertMenuItem(item, nullptr);
            m_menu->syncMenuItem(item);
            connect(&Language::instance(), &Language::changed, item, [this, item, key] {
                item->setText(words(key));
                m_menu->syncMenuItem(item);
            });
        };
        add(u"tray.open"_s, &Tray::openChosen);
        add(u"tray.quit"_s, &Tray::quitChosen);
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
    m_icon->updateToolTip(count > 0 ? words(u"tray.unread"_s, {{u"count"_s, count}}) : QGuiApplication::applicationDisplayName());
}

void Tray::notify(const QString &title, const QString &text, const QImage &picture)
{
    if (m_icon && m_icon->supportsMessages())
        m_icon->showMessage(title, text, picture.isNull() ? appIcon() : QIcon(QPixmap::fromImage(picture)), QPlatformSystemTrayIcon::NoIcon, 6000);
}
