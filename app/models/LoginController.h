#pragma once

#include "CoreClient.h"

#include <QPointer>
#include <QTimer>
#include <QtQmlIntegration/qqmlintegration.h>

// One attempt to sign in at a time, with a code or with a password.
class LoginController : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    Q_PROPERTY(State state READ state NOTIFY changed)
    // An address that an Image can show. Only while waiting for the scan, or for letters to be read.
    Q_PROPERTY(QString codeImage READ codeImage NOTIFY changed)
    // Whoever has scanned the code, as a round picture for an Image. Empty until it is there.
    Q_PROPERTY(QString scannedFace READ scannedFace NOTIFY changed)
    // Whether this is not the first code, so that it has to be scanned once more, or the letters were wrong.
    Q_PROPERTY(bool codeChanged READ codeChanged NOTIFY changed)
    // Who scanned the code.
    Q_PROPERTY(QString scannedName READ scannedName NOTIFY changed)
    // Until the code ends, or until another attempt is allowed.
    Q_PROPERTY(int secondsLeft READ secondsLeft NOTIFY secondsLeftChanged)
    // The server's reason when refused, also when it has refused the last code or new password. 0 if it gave none.
    Q_PROPERTY(qint64 serverCode READ serverCode NOTIFY changed)
    Q_PROPERTY(Error error READ error NOTIFY changed)

public:
    enum State { Idle, Requesting, WaitingScan, WaitingConfirm, CodeEnded, Limited, Refused, Failed, Letters, Code, NewPassword };
    Q_ENUM(State)
    // Those of the engine's error codes that need words of their own.
    enum Error { Other = 0, Network = 2, Timeout = 3, RateLimited = 5, WrongAccount = 8, Unavailable = 9 };
    Q_ENUM(Error)

    explicit LoginController(CoreClient *core = nullptr, QObject *parent = nullptr);
    ~LoginController() override;

    State state() const { return m_state; }
    QString codeImage() const { return m_codeImage; }
    bool codeChanged() const { return m_codeChanged; }
    QString scannedName() const { return m_scannedName; }
    QString scannedFace() const { return m_scannedFace; }
    int secondsLeft() const { return m_secondsLeft; }
    qint64 serverCode() const { return m_serverCode; }
    Error error() const { return m_error; }

    // `renew` is an account whose session has ended. Only its owner is accepted then.
    Q_INVOKABLE void startCode(const QString &renew = {});
    Q_INVOKABLE void startPassword(const QString &phone, const QString &password, const QString &renew = {});
    // For whoever has forgotten the password. Asks for a code, and then for the new one.
    Q_INVOKABLE void startReset(const QString &phone, const QString &renew = {});
    // What somebody has read in the picture, or nothing for another one. Also a code or a new password.
    Q_INVOKABLE void answer(const QString &letters);
    Q_INVOKABLE void cancel();

signals:
    void changed();
    void secondsLeftChanged();
    void finished(const QString &account);

private:
    void begin(quint64 id);
    void follow();
    void countDown();

    QPointer<CoreClient> m_core;
    QTimer m_clock;
    quint64 m_id = 0;
    qint64 m_deadline = 0;
    State m_state = Idle;
    QString m_codeImage;
    bool m_codeChanged = false;
    QString m_scannedName;
    QString m_scannedFace;
    int m_secondsLeft = 0;
    qint64 m_serverCode = 0;
    Error m_error = Other;
};
