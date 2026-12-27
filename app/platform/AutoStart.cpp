#include "AutoStart.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QSettings>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

#if defined(Q_OS_WIN)

void setAutoStart(bool wanted)
{
    QSettings run(u"HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"_s, QSettings::NativeFormat);
    const QString name = QGuiApplication::applicationDisplayName();
    const QString command = u'"' + QDir::toNativeSeparators(QCoreApplication::applicationFilePath()) + u"\" --hidden"_s;
    if (!wanted)
        run.remove(name);
    else if (run.value(name).toString() != command)
        run.setValue(name, command);
}

#else

static void keep(const QString &path, bool wanted, const QString &content)
{
    if (!wanted) {
        QFile::remove(path);
        return;
    }
    QDir().mkpath(QFileInfo(path).path());
    if (QFile file(path); file.open(QFile::WriteOnly | QFile::Truncate))
        file.write(content.toUtf8());
}

void setAutoStart(bool wanted)
{
    const QString id = QCoreApplication::applicationName();
#if defined(Q_OS_MACOS)
    const QString path = QDir::homePath() + u"/Library/LaunchAgents/"_s + id + u".plist"_s;
    const QString program = QCoreApplication::applicationFilePath().toHtmlEscaped();
    keep(path, wanted,
         u"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>Label</key><string>"_s + id
             + u"</string><key>ProgramArguments</key><array><string>"_s + program
             + u"</string><string>--hidden</string></array><key>RunAtLoad</key><true/></dict></plist>\n"_s);
#else
    const QString folder = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
    QString program = QCoreApplication::applicationFilePath();
    // An AppImage runs from a place that changes; this names the file itself.
    if (const QString image = qEnvironmentVariable("APPIMAGE"); !image.isEmpty())
        program = image;
    program.replace(u'\\', u"\\\\"_s).replace(u'"', u"\\\""_s).replace(u'%', u"%%"_s);
    keep(folder + u"/autostart/"_s + id + u".desktop"_s, wanted,
         u"[Desktop Entry]\nType=Application\nName="_s + QGuiApplication::applicationDisplayName() + u"\nExec=\""_s + program
             + u"\" --hidden\n"_s);
#endif
}

#endif
