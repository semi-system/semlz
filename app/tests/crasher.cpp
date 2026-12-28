// Crashes in the way that it is told, for tst_crash.
#include "CrashNotes.h"

#include <QCoreApplication>

#include <cstdlib>
#include <stdexcept>

static int deeper(int depth, volatile int *nowhere)
{
    return depth ? deeper(depth - 1, nowhere) + 1 : *nowhere;
}

int main(int argc, char *argv[])
{
    const QCoreApplication app(argc, argv);
    const QStringList arguments = app.arguments();
    keepCrashNotes(arguments.value(1), QStringLiteral("1.2.3"));
    const QString way = arguments.value(2);
    if (way == QStringLiteral("read"))
        return deeper(3, nullptr);
    if (way == QStringLiteral("abort"))
        std::abort();
    if (way == QStringLiteral("throw"))
        throw std::runtime_error("words that nobody should find in the notes");
    return 0;
}
