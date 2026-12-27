#pragma once

#include "CoreClient.h"

#include <QPointer>
#include <QTimer>
#include <QtQmlIntegration/qqmlintegration.h>

// Asks for a code before the interface shows anything, if the person has set one. Messages go on
// arriving meanwhile.
class AppLock : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    // False for a moment at the start. Until then nothing may be shown.
    Q_PROPERTY(bool known READ known NOTIFY changed)
    // Whether there is a code.
    Q_PROPERTY(bool enabled READ enabled NOTIFY changed)
    Q_PROPERTY(bool locked READ locked NOTIFY changed)
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    // Seconds until another code may be tried.
    Q_PROPERTY(int wait READ wait NOTIFY changed)

public:
    enum Refusal { WrongCode, TooOften, NoKeyStore, NotDeleted };
    Q_ENUM(Refusal)
    static constexpr int ShortestCode = 4;

    explicit AppLock(CoreClient *core = nullptr, QObject *parent = nullptr);

    bool known() const { return m_known; }
    bool enabled() const { return m_enabled; }
    bool locked() const { return m_locked; }
    bool busy() const { return m_request != 0; }
    int wait() const { return m_wait; }

    Q_INVOKABLE void unlock(const QString &code);
    // Does nothing without a code.
    Q_INVOKABLE void lock();
    // Without `fresh`, no code is needed any more.
    Q_INVOKABLE void change(const QString &old, const QString &fresh);
    // Deletes everything on this machine, and then the code.
    Q_INVOKABLE void forget();
    Q_INVOKABLE static bool isLongEnough(const QString &code) { return code.size() >= ShortestCode; }

    // Whoever uses the application puts the locking off.
    bool eventFilter(QObject *watched, QEvent *event) override;

signals:
    void changed();
    void refused(Refusal refusal);
    // The code is what it was asked to be.
    void codeChanged();

private:
    enum Task { Nothing, Looking, Opening, Changing, Forgetting };
    void ask(Task task, quint64 request);
    void answer(int errorCode);
    void restartIdle();

    QPointer<CoreClient> m_core;
    bool m_known = false;
    bool m_enabled = false;
    bool m_locked = false;
    bool m_willBeEnabled = false;
    Task m_task = Nothing;
    quint64 m_request = 0;
    int m_wait = 0;
    QTimer m_idle;
    QTimer m_waiting;
};
