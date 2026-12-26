#include "Bench.h"

#include "ConversationModel.h"
#include "MessageModel.h"

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTimer>

#include <algorithm>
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
constexpr int ScrollFrames = 600;
constexpr qreal ScrollStep = 120; // Pixels per frame: a fast flick.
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
    return drawn;
}

double p95(QList<double> samples)
{
    if (samples.isEmpty())
        return -1;
    std::ranges::sort(samples);
    return samples[qMin(samples.size() - 1, samples.size() * 95 / 100)];
}

double startupMs()
{
    // Set by measure.py just before it starts the process; both use the monotonic clock.
    bool ok = false;
    const qint64 started = qEnvironmentVariable("BENCH_STARTED_NS").toLongLong(&ok);
    const auto now = std::chrono::steady_clock::now().time_since_epoch();
    return ok ? double(std::chrono::nanoseconds(now).count() - started) / 1e6 : -1;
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
    return p95(samples);
}

double scrollP95(QQuickWindow *window, QJsonObject &result)
{
    auto *list = window->findChild<QQuickItem *>(u"messageList"_s);
    if (!list)
        return -1;
    QList<double> samples;
    QElapsedTimer timer;
    for (int frame = 0; frame < ScrollFrames; ++frame) {
        list->setProperty("contentY", list->property("contentY").toReal() - ScrollStep);
        timer.start();
        if (!waitForFrame(window))
            return -1;
        samples.append(double(timer.nsecsElapsed()) / 1e6);
    }
    result[u"scroll_max_frame_ms"_s] = *std::ranges::max_element(samples);
    return p95(samples);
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
        result[u"scroll_p95_frame_ms"_s] = scrollP95(window, result);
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
