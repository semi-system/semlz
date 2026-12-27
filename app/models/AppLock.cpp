#include "AppLock.h"

#include "Preferences.h"

#include <QCoreApplication>
#include <QEvent>

AppLock::AppLock(CoreClient *core, QObject *parent) : QObject(parent), m_core(core)
{
    m_idle.setSingleShot(true);
    connect(&m_idle, &QTimer::timeout, this, &AppLock::lock);
    m_waiting.setInterval(500);
    connect(&m_waiting, &QTimer::timeout, this, [this] {
        m_wait = m_core ? m_core->passcodeWait() : 0;
        if (m_wait == 0)
            m_waiting.stop();
        emit changed();
    });
    connect(&Preferences::instance(), &Preferences::changed, this, &AppLock::restartIdle);
    if (!core) {
        m_known = true;
        return;
    }
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_request && m_task != Nothing)
            answer(errorCode);
    });
    ask(Looking, core->hasPasscode());
    QCoreApplication::instance()->installEventFilter(this);
}

void AppLock::ask(Task task, quint64 request)
{
    m_task = task;
    m_request = request;
    emit changed();
}

void AppLock::answer(int errorCode)
{
    const Task task = m_task;
    m_task = Nothing;
    m_request = 0;
    const bool good = errorCode == 0;
    if (task == Looking) {
        // If the key store does not answer, somebody may have set a code.
        m_enabled = m_locked = errorCode != CoreClient::NotFoundError && errorCode != CoreClient::RejectedError;
        m_known = true;
    } else if (good) {
        if (task == Opening)
            m_locked = false;
        else if (task == Changing)
            m_enabled = m_willBeEnabled;
        else
            m_enabled = m_locked = false;
    }
    restartIdle();
    if (errorCode == CoreClient::RateLimitedError || (!good && task != Looking && m_core->passcodeWait() > 0)) {
        m_wait = m_core->passcodeWait();
        m_waiting.start();
    }
    emit changed();
    if (task == Looking)
        return;
    if (good && task == Changing)
        emit codeChanged();
    if (!good) {
        emit refused(task == Forgetting                                 ? NotDeleted
                     : errorCode == CoreClient::RejectedError           ? WrongCode
                     : errorCode == CoreClient::RateLimitedError        ? TooOften
                                                                        : NoKeyStore);
    }
}

void AppLock::unlock(const QString &code)
{
    if (m_core && m_locked && !busy())
        ask(Opening, m_core->checkPasscode(code));
}

void AppLock::lock()
{
    if (!m_enabled || m_locked)
        return;
    m_locked = true;
    m_idle.stop();
    emit changed();
}

void AppLock::change(const QString &old, const QString &fresh)
{
    if (!m_core || busy() || (!fresh.isEmpty() && !isLongEnough(fresh)))
        return;
    m_willBeEnabled = !fresh.isEmpty();
    ask(Changing, m_core->changePasscode(old, fresh));
}

void AppLock::forget()
{
    if (m_core && m_locked && !busy())
        ask(Forgetting, m_core->forgetPasscode());
}

void AppLock::restartIdle()
{
    const int minutes = Preferences::instance().lockAfter();
    if (m_enabled && !m_locked && minutes > 0)
        m_idle.start(minutes * 60 * 1000);
    else
        m_idle.stop();
}

bool AppLock::eventFilter(QObject *watched, QEvent *event)
{
    switch (event->type()) {
    case QEvent::KeyPress:
    case QEvent::MouseButtonPress:
    case QEvent::MouseMove:
    case QEvent::Wheel:
    case QEvent::TouchBegin:
    case QEvent::InputMethod:
        // Starting a timer again costs nothing worth mentioning, even at every move of the mouse.
        if (m_idle.isActive())
            m_idle.start();
        break;
    default:
        break;
    }
    return QObject::eventFilter(watched, event);
}
