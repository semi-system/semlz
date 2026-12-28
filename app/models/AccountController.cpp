#include "AccountController.h"

#include "PictureProvider.h"

#include <QSettings>

#include <algorithm>

using namespace Qt::StringLiterals;

AccountController::AccountController(CoreClient *core, const QString &settingsFile, QObject *parent)
    : QObject(parent), m_core(core), m_settingsFile(settingsFile)
{
    if (!core)
        return;
    connect(core, &CoreClient::accountsChanged, this, [this] { refresh(m_row.id); });
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_settingsRequest) {
            m_settingsRequest = 0;
            // After a change that was refused, the switch goes back to how things are.
            if (!errorCode)
                m_settings = m_core->takeAccountSettings(request);
            emit settingsChanged();
        }
        const auto task = m_tasks.constFind(request);
        if (task == m_tasks.constEnd())
            return;
        const Task what = *task;
        m_tasks.erase(task);
        if (errorCode)
            emit failed(what);
    });
    refresh(settingsFile.isEmpty() ? QString()
                                   : QSettings(settingsFile, QSettings::IniFormat).value("account").toString());
}

void AccountController::setCurrent(const QString &account)
{
    if (account == m_row.id)
        return;
    refresh(account);
    if (!m_settingsFile.isEmpty())
        QSettings(m_settingsFile, QSettings::IniFormat).setValue("account", m_row.id);
}

QVariantList AccountController::all() const
{
    QVariantList list;
    for (const AccountRow &row : m_rows) {
        list.append(QVariantMap{{u"account"_s, row.id}, {u"name"_s, row.name}, {u"avatar"_s, PictureProvider::source(row.id, row.avatar)}, {u"unread"_s, row.unread}});
    }
    return list;
}

// Shows the wanted account, or the first one if that does not exist.
void AccountController::refresh(const QString &wanted)
{
    if (!m_core)
        return;
    const QList<AccountRow> rows = m_core->accounts();
    const bool listed = rows != m_rows;
    m_rows = rows;
    const auto found = std::ranges::find(rows, wanted, &AccountRow::id);
    const AccountRow next = found != rows.end() ? *found : rows.value(0);
    const bool other = next.id != m_row.id;
    const bool different = next != m_row;
    m_row = next;
    if (listed)
        emit allChanged();
    if (different)
        emit changed();
    if (other) {
        m_settings = {};
        m_settingsRequest = 0;
        emit settingsChanged();
        emit currentChanged();
    }
}

void AccountController::signOut()
{
    if (m_core && !m_row.id.isEmpty())
        m_tasks.insert(m_core->signOut(m_row.id), SigningOut);
}

void AccountController::deleteData()
{
    if (m_core && !m_row.id.isEmpty())
        m_tasks.insert(m_core->deleteData(m_row.id), Deleting);
}

void AccountController::reopen()
{
    if (m_core && !m_row.id.isEmpty())
        m_tasks.insert(m_core->reopen(m_row.id), Reopening);
}

void AccountController::loadSettings()
{
    if (m_core && !m_row.id.isEmpty())
        m_settingsRequest = m_core->loadAccountSettings(m_row.id);
}

void AccountController::changeSetting(const QString &name, int value)
{
    if (!m_core || m_row.id.isEmpty())
        return;
    m_settingsRequest = m_core->changeSetting(m_row.id, name, value);
    m_tasks.insert(m_settingsRequest, ChangingSettings);
}
