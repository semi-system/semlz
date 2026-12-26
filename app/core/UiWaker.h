#pragma once

#include <QMutex>
#include <QObject>

#include <functional>
#include <memory>

// Carries wake-ups from any thread to the thread of a QObject, and stops doing so once that
// object is gone, even if the Rust side still runs.
class UiWaker
{
public:
    class Target
    {
    public:
        Target(QObject *receiver, std::function<void()> callback);
        // No callback is posted after this returns. Call it before the receiver is destroyed.
        void detach();

    private:
        friend class UiWaker;
        QMutex m_mutex;
        QObject *m_receiver;
        std::function<void()> m_callback;
    };

    explicit UiWaker(std::shared_ptr<Target> target);
    // Safe to call from any thread.
    void wake() const;

private:
    std::shared_ptr<Target> m_target;
};
