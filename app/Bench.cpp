#include "Bench.h"

#include "ConversationModel.h"
#include "MessageModel.h"

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMutex>
#include <QPropertyAnimation>
#include <QQuickItem>
#include <QQuickWindow>
#include <QScreen>
#include <QTimer>

#include <algorithm>
#include <atomic>
#include <chrono>

#if defined(Q_OS_WIN)
#include <qt_windows.h>

#include <psapi.h>
#else
#include <sys/resource.h>
#endif
#if defined(__GLIBC__)
#include <malloc.h>
#endif
#if defined(Q_OS_MACOS)
#include <mach/mach.h>
#endif

using namespace Qt::StringLiterals;

namespace {

constexpr int Switches = 100;
constexpr int ScrollFrames = 400;
constexpr qreal ScrollStep = 120; // Pixels per frame: a fast flick.
constexpr int AnimationMs = 3000;
constexpr qreal AnimationPixels = 12000;
constexpr int SettleMs = 1000;
constexpr int IdleMs = 5000;

// Memory only this process pays for. Never trimmed first: that would hide the real cost.
double privateMegabytes()
{
#if defined(Q_OS_WIN)
    PROCESS_MEMORY_COUNTERS_EX counters{};
    if (GetProcessMemoryInfo(GetCurrentProcess(),
                             reinterpret_cast<PROCESS_MEMORY_COUNTERS *>(&counters), sizeof counters))
        return double(counters.PrivateUsage) / 1048576;
#elif defined(Q_OS_MACOS)
    task_vm_info_data_t info;
    mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    if (task_info(mach_task_self(), TASK_VM_INFO, task_info_t(&info), &count) == KERN_SUCCESS)
        return double(info.phys_footprint) / 1048576;
#else
    QFile file(u"/proc/self/smaps_rollup"_s);
    if (file.open(QIODevice::ReadOnly)) {
        for (const QByteArray &line : file.readAll().split('\n')) {
            if (line.startsWith("Pss:"))
                return line.mid(4).simplified().split(' ').first().toDouble() / 1024;
        }
    }
#endif
    return -1;
}

// Splits the allocator's memory into what is in use and what it merely keeps for later.
void addHeapFigures(QJsonObject &result, const QString &suffix)
{
#if defined(__GLIBC__)
    const struct mallinfo2 heap = mallinfo2();
    result[u"heap_used_mb_"_s + suffix] = double(heap.uordblks + heap.hblkhd) / 1048576;
    result[u"heap_kept_mb_"_s + suffix] = double(heap.fordblks) / 1048576;
#else
    Q_UNUSED(result)
    Q_UNUSED(suffix)
#endif
}

double cpuSeconds()
{
#if defined(Q_OS_WIN)
    FILETIME created, exited, kernel, user;
    GetProcessTimes(GetCurrentProcess(), &created, &exited, &kernel, &user);
    const auto seconds = [](const FILETIME &time) {
        return double(quint64(time.dwHighDateTime) << 32 | time.dwLowDateTime) / 1e7;
    };
    return seconds(kernel) + seconds(user);
#else
    rusage usage{};
    getrusage(RUSAGE_SELF, &usage);
    const auto seconds = [](const timeval &time) { return double(time.tv_sec) + double(time.tv_usec) / 1e6; };
    return seconds(usage.ru_utime) + seconds(usage.ru_stime);
#endif
}

void wait(int ms)
{
    QEventLoop loop;
    QTimer::singleShot(ms, &loop, &QEventLoop::quit);
    loop.exec();
}

bool waitForFrame(QQuickWindow *window)
{
    QEventLoop loop;
    bool drawn = false;
    QObject::connect(window, &QQuickWindow::frameSwapped, &loop, [&] {
        drawn = true;
        loop.quit();
    }, Qt::QueuedConnection);
    QTimer::singleShot(5000, &loop, &QEventLoop::quit);
    window->update();
    loop.exec();
    // Everything here runs inside one event, and Qt would keep old rows until that is over.
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
    return drawn;
}

double percentile(QList<double> samples, int percent)
{
    if (samples.isEmpty())
        return -1;
    std::ranges::sort(samples);
    return samples[qMin(samples.size() - 1, samples.size() * percent / 100)];
}

double startupMs()
{
    // Set by measure.py just before it starts the process; both use the monotonic clock.
    bool ok = false;
    const qint64 started = qEnvironmentVariable("BENCH_STARTED_NS").toLongLong(&ok);
    const auto now = std::chrono::steady_clock::now().time_since_epoch();
    if (ok)
        return double(std::chrono::nanoseconds(now).count() - started) / 1e6;
#if defined(Q_OS_WIN)
    FILETIME created, exited, kernel, user, current;
    GetProcessTimes(GetCurrentProcess(), &created, &exited, &kernel, &user);
    GetSystemTimePreciseAsFileTime(&current);
    const auto ticks = [](const FILETIME &time) { return qint64(quint64(time.dwHighDateTime) << 32 | time.dwLowDateTime); };
    return double(ticks(current) - ticks(created)) / 1e4;
#else
    return -1;
#endif
}

double switchP95(QQuickWindow *window, ConversationModel &conversations, MessageModel &messages)
{
    QList<double> samples;
    for (int n = 0; n < Switches; ++n) {
        const int row = n * 7 % qMax(1, conversations.rowCount());
        QElapsedTimer timer;
        timer.start();
        messages.setConversationKey(
            conversations.index(row).data(ConversationModel::KeyRole).toString());
        while (messages.rowCount() == 0 && timer.elapsed() < 5000)
            QCoreApplication::processEvents(QEventLoop::WaitForMoreEvents, 10);
        if (!waitForFrame(window))
            return -1;
        samples.append(double(timer.nsecsElapsed()) / 1e6);
    }
    return percentile(samples, 95);
}

// The work of one frame while scrolling: loading older messages and building rows on the GUI
// thread, then synchronising and drawing. Waiting for the display is not part of it.
double scrollWorkP95(QQuickWindow *window, QQuickItem *list, QJsonObject &result)
{
    QElapsedTimer renderTimer;
    std::atomic<qint64> renderNs = 0;
    QObject scope; // Disconnects both when this function returns.
    QObject::connect(window, &QQuickWindow::beforeSynchronizing, &scope,
                     [&] { renderTimer.start(); }, Qt::DirectConnection);
    QObject::connect(window, &QQuickWindow::afterRendering, &scope,
                     [&] { renderNs = renderTimer.nsecsElapsed(); }, Qt::DirectConnection);

    QList<double> samples;
    for (int frame = 0; frame < ScrollFrames; ++frame) {
        QElapsedTimer guiTimer;
        guiTimer.start();
        list->setProperty("contentY", list->property("contentY").toReal() - ScrollStep);
        QMetaObject::invokeMethod(list, "forceLayout");
        const qint64 guiNs = guiTimer.nsecsElapsed();
        if (!waitForFrame(window))
            return -1;
        samples.append(double(guiNs + renderNs) / 1e6);
    }
    result[u"frame_work_p50_ms"_s] = percentile(samples, 50);
    result[u"frame_work_p99_ms"_s] = percentile(samples, 99);
    result[u"frame_work_max_ms"_s] = percentile(samples, 100);
    return percentile(samples, 95);
}

// Plays a real scroll animation and compares it with what the display could show.
void animationFigures(QQuickWindow *window, QQuickItem *list, QJsonObject &result)
{
    QMutex mutex;
    QList<qint64> shown;
    QElapsedTimer clock;
    QObject scope;
    QObject::connect(window, &QQuickWindow::frameSwapped, &scope, [&] {
        const QMutexLocker lock(&mutex);
        shown.append(clock.nsecsElapsed());
    }, Qt::DirectConnection);

    QPropertyAnimation animation(list, "contentY");
    animation.setDuration(AnimationMs);
    animation.setEndValue(list->property("contentY").toReal() - AnimationPixels);
    QEventLoop loop;
    QObject::connect(&animation, &QPropertyAnimation::finished, &loop, &QEventLoop::quit);
    clock.start();
    animation.start();
    loop.exec();
    const double elapsed = double(clock.nsecsElapsed()) / 1e6;
    scope.disconnect();
    QObject::disconnect(window, nullptr, &scope, nullptr);

    const QMutexLocker lock(&mutex);
    const double refresh = window->screen()->refreshRate();
    int late = 0;
    for (qsizetype n = 1; n < shown.size(); ++n)
        late += double(shown[n] - shown[n - 1]) / 1e6 > 1500 / refresh;
    result[u"display_hz"_s] = refresh;
    result[u"animation_fps"_s] = double(shown.size()) * 1000 / elapsed;
    result[u"late_frames_percent"_s] = 100.0 * late / qMax<qsizetype>(1, shown.size() - 1);
    // What nobody can see, because the display shows only so many.
    result[u"surplus_frames_percent"_s] = qMax(0.0, 100 * (double(shown.size()) * 1000 / elapsed / refresh - 1));
    result[u"animation_speed_error_percent"_s] = 100 * qAbs(elapsed - AnimationMs) / AnimationMs;
}

} // namespace

void startBench(QQuickWindow *window, ConversationModel &conversations, MessageModel &messages,
                const QString &outputFile, std::function<void()> destroyInterface)
{
    QTimer::singleShot(0, window, [=, &conversations, &messages] {
        QJsonObject result;
        const bool drawn = conversations.rowCount() > 0 && waitForFrame(window);
        result[u"startup_ms"_s] = drawn ? startupMs() : -1;
        result[u"switch_p95_ms"_s] = switchP95(window, conversations, messages);
        if (auto *list = window->findChild<QQuickItem *>(u"messageList"_s)) {
            result[u"frame_work_p95_ms"_s] = scrollWorkP95(window, list, result);
            animationFigures(window, list, result);
        }
        wait(SettleMs);
        result[u"private_mb_active"_s] = privateMegabytes();
        addHeapFigures(result, u"active"_s);

        // Deleting the window from its own timer callback would pull the ground from under it.
        QTimer::singleShot(0, qApp, [=] {
            QJsonObject figures = result;
            destroyInterface();
            wait(SettleMs);
            figures[u"private_mb_hidden"_s] = privateMegabytes();
            addHeapFigures(figures, u"hidden"_s);
            const double before = cpuSeconds();
            wait(IdleMs);
            figures[u"idle_cpu_percent"_s] = (cpuSeconds() - before) * 1000 / IdleMs * 100;

            QFile file(outputFile);
            const QByteArray json = QJsonDocument(figures).toJson();
            const bool saved = file.open(QIODevice::WriteOnly) && file.write(json) == json.size();
            QCoreApplication::exit(saved ? 0 : 1);
        });
    });
}
