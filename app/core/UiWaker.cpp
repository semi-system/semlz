#include "UiWaker.h"

#include <QMetaObject>
#include <QMutexLocker>

#include <utility>

UiWaker::Target::Target(QObject *receiver, std::function<void()> callback)
    : m_receiver(receiver), m_callback(std::move(callback))
{
}

void UiWaker::Target::detach()
{
    const QMutexLocker lock(&m_mutex);
    m_receiver = nullptr;
}

UiWaker::UiWaker(std::shared_ptr<Target> target) : m_target(std::move(target)) {}

void UiWaker::wake() const
{
    // Held while posting, so the receiver cannot be destroyed in between. Once posted, Qt
    // itself discards the call if the receiver goes away first.
    const QMutexLocker lock(&m_target->m_mutex);
    if (m_target->m_receiver)
        QMetaObject::invokeMethod(m_target->m_receiver, m_target->m_callback, Qt::QueuedConnection);
}
