#include "LoginController.h"

#include <QDateTime>

using namespace Qt::StringLiterals;

LoginController::LoginController(CoreClient *core, QObject *parent) : QObject(parent), m_core(core)
{
    m_clock.setInterval(1000);
    connect(&m_clock, &QTimer::timeout, this, &LoginController::countDown);
    if (!core)
        return;
    connect(core, &CoreClient::loginChanged, this, [this](quint64 id) {
        if (id == m_id)
            follow();
    });
}

LoginController::~LoginController()
{
    if (m_core && m_id)
        m_core->cancelLogin(m_id);
}

void LoginController::startCode(const QString &renew)
{
    cancel();
    if (m_core)
        begin(m_core->startLogin(renew));
}

void LoginController::startPassword(const QString &phone, const QString &password, const QString &renew)
{
    cancel();
    if (m_core)
        begin(m_core->startPasswordLogin(phone, password, renew));
}

void LoginController::startReset(const QString &phone, const QString &renew)
{
    cancel();
    if (m_core)
        begin(m_core->startPasswordReset(phone, renew));
}

void LoginController::answer(const QString &letters)
{
    if (m_core && m_id && (m_state == Letters || m_state == Code || m_state == NewPassword))
        m_core->answerLogin(m_id, letters);
}

void LoginController::begin(quint64 id)
{
    m_id = id;
    m_state = Requesting;
    emit changed();
}

void LoginController::cancel()
{
    if (m_core && m_id)
        m_core->cancelLogin(m_id);
    m_id = 0;
    m_clock.stop();
    m_codeImage.clear();
    m_scannedName.clear();
    if (std::exchange(m_state, Idle) != Idle)
        emit changed();
}

void LoginController::follow()
{
    const LoginStatus status = m_core->login(m_id);
    if (status.step == LoginStatus::Authorized) {
        cancel(); // Nothing is left to cancel; this lets the engine forget it.
        emit finished(status.account);
        return;
    }
    m_codeImage.clear();
    m_codeChanged = status.again;
    m_scannedName = status.name;
    m_serverCode = 0;
    m_deadline = 0;
    switch (status.step) {
    case LoginStatus::Gone:
    case LoginStatus::Authorized:
        return;
    case LoginStatus::Requesting:
        m_state = Requesting;
        break;
    case LoginStatus::WaitingScan:
        m_state = WaitingScan;
        m_codeImage = u"data:image/png;base64,"_s + QString::fromLatin1(status.png.toBase64());
        m_deadline = status.expiresAt;
        break;
    case LoginStatus::Letters:
        m_state = Letters;
        // The real ones are JPEG. Whoever shows it looks at what is in it.
        m_codeImage = u"data:image/jpeg;base64,"_s + QString::fromLatin1(status.png.toBase64());
        m_deadline = status.expiresAt;
        break;
    case LoginStatus::WaitingConfirm:
        m_state = WaitingConfirm;
        break;
    case LoginStatus::Expired:
        m_state = CodeEnded;
        break;
    case LoginStatus::Limited:
        m_state = Limited;
        m_deadline = QDateTime::currentMSecsSinceEpoch() + status.retryAfter * qint64(1000);
        break;
    case LoginStatus::Code:
        m_state = Code;
        m_serverCode = status.code;
        break;
    case LoginStatus::NewPassword:
        m_state = NewPassword;
        m_serverCode = status.code;
        break;
    case LoginStatus::Refused:
        m_state = Refused;
        m_serverCode = status.code;
        break;
    case LoginStatus::Failed:
        m_state = Failed;
        switch (status.code) {
        case Network:
        case Timeout:
        case RateLimited:
        case WrongAccount:
        case Unavailable:
            m_error = Error(status.code);
            break;
        default:
            m_error = Other;
        }
        break;
    }
    countDown();
    emit changed();
}

void LoginController::countDown()
{
    const qint64 left = m_deadline - QDateTime::currentMSecsSinceEpoch();
    const int seconds = int(qMax<qint64>(0, (left + 999) / 1000));
    if (seconds > 0)
        m_clock.start();
    else
        m_clock.stop();
    if (std::exchange(m_secondsLeft, seconds) != seconds)
        emit secondsLeftChanged();
}
