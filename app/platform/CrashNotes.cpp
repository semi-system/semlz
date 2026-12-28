#include "CrashNotes.h"

#include <QCoreApplication>
#include <QFile>
#include <QFileInfo>
#include <QXmlStreamReader>

#include <atomic>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <exception>

#if defined(Q_OS_WIN)
#include <windows.h>
#include <winevt.h>
#else
#include <cxxabi.h>
#include <dlfcn.h>
#include <execinfo.h>
#include <fcntl.h>
#include <unistd.h>
#endif

using namespace Qt::StringLiterals;

namespace {

constexpr int MostFrames = 48;

// Everything is ready before anything happens: a crashed program can hardly ask for memory.
#if defined(Q_OS_WIN)
wchar_t place[1024];
#else
char place[1024];
char stackForHandler[64 * 1024];
#endif
char versionText[32];
std::atomic_flag written;

class Notes
{
public:
    Notes()
    {
#if defined(Q_OS_WIN)
        m_file = CreateFileW(place, GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
#else
        m_file = ::open(place, O_WRONLY | O_CREAT | O_TRUNC, 0600);
#endif
    }
    ~Notes()
    {
#if defined(Q_OS_WIN)
        if (m_file != INVALID_HANDLE_VALUE)
            CloseHandle(m_file);
#else
        if (m_file >= 0)
            ::close(m_file);
#endif
    }
    template<typename... Values>
    void write(const char *form, Values... values)
    {
        char line[256];
        const int length = std::snprintf(line, sizeof line, form, values...);
        if (length <= 0)
            return;
        const auto size = std::min<size_t>(size_t(length), sizeof line - 1);
#if defined(Q_OS_WIN)
        DWORD done = 0;
        if (m_file != INVALID_HANDLE_VALUE)
            WriteFile(m_file, line, DWORD(size), &done, nullptr);
#else
        if (m_file >= 0 && ::write(m_file, line, size) < 0)
            return;
#endif
    }
    void begin(const char *what) { write("%s, at %lld: %s\n", versionText, static_cast<long long>(std::time(nullptr)), what); }
    // Only the name of the file: its folder can name a person.
    void frame(const void *address)
    {
#if defined(Q_OS_WIN)
        HMODULE module = nullptr;
        wchar_t path[1024];
        if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                                static_cast<LPCWSTR>(address), &module)
            || !GetModuleFileNameW(module, path, DWORD(std::size(path))))
            return write("  somewhere else\n");
        const wchar_t *name = std::wcsrchr(path, L'\\');
        write("  %ls+0x%llx\n", name ? name + 1 : path,
              static_cast<unsigned long long>(static_cast<const char *>(address) - reinterpret_cast<const char *>(module)));
#else
        Dl_info info;
        if (!dladdr(address, &info) || !info.dli_fname)
            return write("  somewhere else\n");
        const char *name = std::strrchr(info.dli_fname, '/');
        write("  %s+0x%llx\n", name ? name + 1 : info.dli_fname,
              static_cast<unsigned long long>(static_cast<const char *>(address) - static_cast<const char *>(info.dli_fbase)));
#endif
    }

private:
#if defined(Q_OS_WIN)
    HANDLE m_file;
#else
    int m_file;
#endif
};

#if defined(Q_OS_WIN)

void walk(Notes &notes, CONTEXT at)
{
    for (int n = 0; n < MostFrames && at.Rip; ++n) {
        notes.frame(reinterpret_cast<const void *>(at.Rip));
        DWORD64 base = 0;
        if (const PRUNTIME_FUNCTION function = RtlLookupFunctionEntry(at.Rip, &base, nullptr)) {
            void *data = nullptr;
            DWORD64 frame = 0;
            RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, at.Rip, function, &at, &data, &frame, nullptr);
        } else {
            // One that calls nothing, or a jump to nowhere. What called it is on top of the stack.
            MEMORY_BASIC_INFORMATION known;
            if (!VirtualQuery(reinterpret_cast<const void *>(at.Rsp), &known, sizeof known) || known.State != MEM_COMMIT)
                return;
            at.Rip = *reinterpret_cast<const DWORD64 *>(at.Rsp);
            at.Rsp += sizeof(DWORD64);
        }
    }
}

LONG WINAPI crashed(EXCEPTION_POINTERS *about)
{
    if (!written.test_and_set()) {
        char what[64];
        const EXCEPTION_RECORD &error = *about->ExceptionRecord;
        const bool isAccess = error.ExceptionCode == EXCEPTION_ACCESS_VIOLATION && error.NumberParameters >= 2;
        std::snprintf(what, sizeof what, isAccess ? "error %08lx, %s" : "error %08lx", error.ExceptionCode,
                      isAccess && error.ExceptionInformation[0] ? "writing" : "reading");
        Notes notes;
        notes.begin(what);
        walk(notes, *about->ContextRecord);
    }
    return EXCEPTION_CONTINUE_SEARCH; // The system does what it always does.
}

void writeHere(const char *what)
{
    if (written.test_and_set())
        return;
    CONTEXT here;
    RtlCaptureContext(&here);
    Notes notes;
    notes.begin(what);
    walk(notes, here);
}

QStringList eventsSince(const QDateTime &since)
{
    const qint64 age = std::max<qint64>(0, since.msecsTo(QDateTime::currentDateTime()));
    const QString query = u"*[System[Provider[@Name='Application Error'] and (EventID=1000) and TimeCreated[timediff(@SystemTime) <= %1]]]"_s.arg(age);
    QStringList events;
    const EVT_HANDLE found = EvtQuery(nullptr, L"Application", reinterpret_cast<LPCWSTR>(query.utf16()), EvtQueryChannelPath | EvtQueryReverseDirection);
    if (!found)
        return events;
    EVT_HANDLE event = nullptr;
    DWORD count = 0;
    while (events.size() < 50 && EvtNext(found, 1, &event, 500, 0, &count) && count) {
        DWORD size = 0, properties = 0;
        EvtRender(nullptr, event, EvtRenderEventXml, 0, nullptr, &size, &properties);
        QByteArray text(qsizetype(size), 0);
        if (size && EvtRender(nullptr, event, EvtRenderEventXml, size, text.data(), &size, &properties))
            events.append(QString::fromWCharArray(reinterpret_cast<const wchar_t *>(text.constData())));
        EvtClose(event);
    }
    EvtClose(found);
    return events;
}

#else

void writeHere(const char *what)
{
    if (written.test_and_set())
        return;
    Notes notes;
    notes.begin(what);
    void *frames[MostFrames];
    const int count = backtrace(frames, MostFrames);
    for (int n = 0; n < count; ++n)
        notes.frame(frames[n]);
}

#endif

extern "C" void signalled(int signal)
{
    char what[32];
    std::snprintf(what, sizeof what, "signal %d", signal);
    writeHere(what);
    std::signal(signal, SIG_DFL);
    std::raise(signal);
}

[[noreturn]] void terminated()
{
    writeHere("nobody has caught an exception");
    std::abort();
}

} // namespace

void keepCrashNotes(const QString &file, const QString &version)
{
    qstrncpy(versionText, version.toUtf8().constData(), sizeof versionText);
    std::set_terminate(terminated);
#if defined(Q_OS_WIN)
    const std::wstring wide = file.toStdWString();
    if (wide.size() >= std::size(place))
        return;
    std::wmemcpy(place, wide.c_str(), wide.size() + 1);
    SetUnhandledExceptionFilter(crashed);
    std::signal(SIGABRT, signalled);
#else
    qstrncpy(place, QFile::encodeName(file).constData(), sizeof place);
    // The first time, it loads a library.
    void *once[1];
    backtrace(once, 1);
    // Whoever has used up the stack needs another one.
    stack_t other{};
    other.ss_sp = stackForHandler;
    other.ss_size = sizeof stackForHandler;
    sigaltstack(&other, nullptr);
    struct sigaction act{};
    act.sa_handler = signalled;
    act.sa_flags = SA_ONSTACK;
    sigemptyset(&act.sa_mask);
    for (const int signal : {SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT})
        sigaction(signal, &act, nullptr);
#endif
}

QString notesFromEvent(const QString &xml, const QString &program)
{
    QStringList values;
    qint64 when = 0;
    QXmlStreamReader reader(xml);
    while (!reader.atEnd()) {
        if (reader.readNext() != QXmlStreamReader::StartElement)
            continue;
        if (reader.name() == u"TimeCreated")
            when = QDateTime::fromString(reader.attributes().value(u"SystemTime"_s).toString(), Qt::ISODateWithMs).toSecsSinceEpoch();
        else if (reader.name() == u"Data")
            values.append(reader.readElementText());
    }
    // The program, its version and time, the module, its version and time, the error and the place.
    if (values.size() < 8 || values[0].compare(program, Qt::CaseInsensitive) != 0)
        return {};
    return u"%1, at %2: error %3, as the system tells\n  %4+0x%5\n"_s.arg(values[1]).arg(when).arg(values[6], values[3], QString::number(values[7].toULongLong(nullptr, 16), 16));
}

static bool moveNotes(const QString &fresh, const QString &kept, const QDateTime &since)
{
    if (QFileInfo::exists(fresh)) {
        QFile::remove(kept);
        return QFile::rename(fresh, kept);
    }
#if defined(Q_OS_WIN)
    if (!since.isValid())
        return false;
    const QString program = QFileInfo(QCoreApplication::applicationFilePath()).fileName();
    const QStringList events = eventsSince(since);
    for (const QString &event : events) {
        const QString notes = notesFromEvent(event, program);
        QFile file(kept);
        if (!notes.isEmpty() && file.open(QFile::WriteOnly))
            return file.write(notes.toUtf8()) > 0;
    }
#else
    Q_UNUSED(since)
#endif
    return false;
}

bool takeCrashNotes(const QString &fresh, const QString &kept, const QDateTime &since, const QString &steps)
{
    if (!moveNotes(fresh, kept, since))
        return false;
    QFile notes(kept), before(steps);
    if (!steps.isEmpty() && before.open(QFile::ReadOnly) && notes.open(QFile::Append))
        notes.write("What was done before, in seconds since the start:\n" + before.readAll());
    return true;
}
