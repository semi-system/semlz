#include "Support.h"

#include <QCoreApplication>
#include <QDate>
#include <QDesktopServices>
#include <QDir>
#include <QFileInfo>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>
#include <QSysInfo>
#include <QUrlQuery>

using namespace Qt::StringLiterals;

namespace {

const QString Page = QStringLiteral(APP_PAGE);
QString logFile;
QString crashFile;
bool crashIsNew = false;

} // namespace

void Support::setLog(const QString &file)
{
    logFile = file;
}

void Support::setCrash(const QString &file, bool isNew)
{
    crashFile = file;
    crashIsNew = isNew;
}

bool Support::takeCrash()
{
    return std::exchange(crashIsNew, false);
}

QString Support::trouble(const QString &message)
{
    // The words of Qt itself. They explain what is missing on the screen afterwards.
    if (const QString lost = u"Graphics device lost"_s; message.startsWith(lost))
        return lost;
    static const QRegularExpression form(
        u"^qrc:/qt/qml/App/(\\w+\\.(?:qml|js):\\d+)(?::\\d+)?: (?:QML \\w+: )?"
        "(\\w*Error(?:: (?:Cannot (?:read|call|set|convert)\\b[^:]*?(?: of | to )(?:undefined|null)|\\w+ is not defined))?|Unable to assign|Binding loop)"_s);
    const QRegularExpressionMatch match = form.match(message);
    return match.hasMatch() ? match.captured(1) + u": "_s + match.captured(2) : QString();
}

QUrl Support::reportPage(const QString &version, const QString &system)
{
    QUrlQuery query;
    query.addQueryItem(u"template"_s, u"bug.yml"_s);
    query.addQueryItem(u"version"_s, version);
    query.addQueryItem(u"system"_s, system);
    QUrl page(Page + u"/issues/new"_s);
    page.setQuery(query);
    return page;
}

QString Support::website()
{
    return Page;
}

void Support::openWebsite() const
{
    QDesktopServices::openUrl(QUrl(Page));
}

void Support::report() const
{
    QDesktopServices::openUrl(reportPage(QCoreApplication::applicationVersion(), QSysInfo::prettyProductName()));
}

QUrl Support::placeForLog() const
{
    const QDir folder(QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation));
    const QString name = QCoreApplication::applicationName() + QDate::currentDate().toString(u"'-log-'yyyy-MM-dd'.txt'"_s);
    return QUrl::fromLocalFile(folder.filePath(name));
}

void Support::saveLog(const QUrl &file)
{
    QFile now(logFile);
    // What was written before the log became too long. As in the engine.
    QFile before(QFileInfo(logFile).dir().filePath(QFileInfo(logFile).completeBaseName() + u".old.txt"_s));
    const QString path = file.toLocalFile();
    // Two files that do not exist would be the same for Qt.
    const auto isLog = [&](const QFile &one) { return QFileInfo::exists(path) && QFileInfo(one.fileName()) == QFileInfo(path); };
    QSaveFile copy(path);
    if (path.isEmpty() || isLog(now) || isLog(before) || !now.open(QFile::ReadOnly) || !copy.open(QFile::WriteOnly))
        return emit logNotSaved();
    if (before.open(QFile::ReadOnly))
        copy.write(before.readAll());
    copy.write(now.readAll());
    if (QFile crash(crashFile); !crashFile.isEmpty() && crash.open(QFile::ReadOnly))
        copy.write("\nThe last crash:\n" + crash.readAll());
    if (copy.commit())
        emit logSaved(path);
    else
        emit logNotSaved();
}

void Support::openPrivacy() const
{
    QDesktopServices::openUrl(QUrl(Page + u"/blob/main/PRIVACY.md"_s));
}
