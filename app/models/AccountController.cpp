#include "AccountController.h"

#include <algorithm>

AccountController::AccountController(CoreClient *core, QObject *parent)
    : QObject(parent), m_core(core)
{
    if (!core)
        return;
    connect(core, &CoreClient::accountsChanged, this, [this] { refresh(m_row.id); });
    refresh({});
}

void AccountController::setCurrent(const QString &account)
{
    if (account != m_row.id)
        refresh(account);
}

// Shows the wanted account, or the first one if that does not exist.
void AccountController::refresh(const QString &wanted)
{
    if (!m_core)
        return;
    const QList<AccountRow> rows = m_core->accounts();
    const auto found = std::ranges::find(rows, wanted, &AccountRow::id);
    const AccountRow next = found != rows.end() ? *found : rows.value(0);
    if (next == m_row)
        return;
    const bool other = next.id != m_row.id;
    m_row = next;
    emit changed();
    if (other)
        emit currentChanged();
}

void AccountController::signOut(bool deleteData)
{
    if (!m_core || m_row.id.isEmpty())
        return;
    if (deleteData)
        m_core->deleteData(m_row.id);
    else
        m_core->signOut(m_row.id);
}
