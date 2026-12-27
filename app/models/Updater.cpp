#include "Updater.h"

#include "Preferences.h"

#include <QDesktopServices>
#include <QQmlEngine>
#include <QUrl>

#include <chrono>

using namespace Qt::StringLiterals;
using namespace std::chrono_literals;

Updater &Updater::instance()
{
    static Updater updater;
    return updater;
}

Updater *Updater::create(QQmlEngine *, QJSEngine *)
{
    QQmlEngine::setObjectOwnership(&instance(), QQmlEngine::CppOwnership);
    return &instance();
}

void Updater::start(CoreClient *core, const QString &current, const QString &ending, const QString &folder)
{
    if (m_core)
        disconnect(m_core, nullptr, this, nullptr);
    m_core = core;
    m_current = current;
    m_ending = ending;
    m_folder = folder;
    m_release = {};
    m_request = 0;
    set(Idle);
    connect(core, &CoreClient::progressed, this, [this](quint64 request) {
        if (request != m_request || m_state != Fetching)
            return;
        m_progress = m_core->progress(request);
        emit changed();
    });
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        m_request = 0;
        if (errorCode)
            return set(Failed);
        if (m_state == Fetching) {
            const QString installer = m_core->takePath(request);
            set(Ready);
            emit ready(installer);
            return;
        }
        m_release = m_core->takeRelease(request);
        const bool wanted = !m_release.version.isEmpty() && m_release.version != m_dismissed;
        set(wanted ? Available : Current);
    });
}

void Updater::keepLooking()
{
    const auto lookIfWanted = [this] {
        if (Preferences::instance().lookForUpdates())
            look();
    };
    connect(&m_daily, &QTimer::timeout, this, lookIfWanted);
    m_daily.start(24h);
    // The start has more important things to do.
    QTimer::singleShot(20s, this, lookIfWanted);
}

void Updater::set(State state)
{
    m_state = state;
    m_progress = 0;
    emit changed();
}

void Updater::look()
{
    if (!m_core || m_request || m_state == Ready)
        return;
    m_request = m_core->lookForUpdate(m_current);
    set(Looking);
}

void Updater::get()
{
    if (!m_core || m_request || m_release.version.isEmpty())
        return;
    if (!installs())
        return openPage();
    m_request = m_core->fetchUpdate(m_ending, m_folder);
    set(Fetching);
}

void Updater::openPage() const
{
    if (const QUrl page(m_release.page); page.scheme() == u"https" && page.host() == u"github.com")
        QDesktopServices::openUrl(page);
}

void Updater::dismiss()
{
    m_dismissed = m_release.version;
    m_release = {};
    set(Current);
}
