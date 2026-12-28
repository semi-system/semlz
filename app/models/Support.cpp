#include "Support.h"

#include <QCoreApplication>
#include <QDate>
#include <QDesktopServices>
#include <QDir>
#include <QFileInfo>
#include <QSaveFile>
#include <QStandardPaths>
#include <QSysInfo>
#include <QUrlQuery>

using namespace Qt::StringLiterals;

namespace {

const QString Page = QStringLiteral(APP_PAGE);
QString logFile;

} // namespace

void Support::setLog(const QString &file)
{
    logFile = file;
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
    const auto isLog = [&](const QFile &one) { return QFileInfo(one.fileName()) == QFileInfo(path); };
    QSaveFile copy(path);
    if (path.isEmpty() || isLog(now) || isLog(before) || !now.open(QFile::ReadOnly) || !copy.open(QFile::WriteOnly))
        return emit logNotSaved();
    if (before.open(QFile::ReadOnly))
        copy.write(before.readAll());
    copy.write(now.readAll());
    if (copy.commit())
        emit logSaved(path);
    else
        emit logNotSaved();
}

void Support::openPrivacy() const
{
    QDesktopServices::openUrl(QUrl(Page + u"/blob/main/PRIVACY.md"_s));
}
