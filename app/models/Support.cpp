#include "Support.h"

#include <QCoreApplication>
#include <QDesktopServices>
#include <QFileInfo>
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

void Support::openLog() const
{
    if (QFileInfo::exists(logFile))
        QDesktopServices::openUrl(QUrl::fromLocalFile(logFile));
}

void Support::openPrivacy() const
{
    QDesktopServices::openUrl(QUrl(Page + u"/blob/main/PRIVACY.md"_s));
}
