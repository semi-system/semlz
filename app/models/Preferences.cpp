#include "Preferences.h"

#include <QDir>
#include <QFileInfo>
#include <QMetaProperty>
#include <QQmlEngine>
#include <QSettings>
#include <QStandardPaths>
#include <QUrl>

using namespace Qt::StringLiterals;

namespace {

const QString Group = u"choices/"_s;

template<typename Use>
void forEachChoice(Use use)
{
    const QMetaObject &type = Preferences::staticMetaObject;
    for (int n = type.propertyOffset(); n < type.propertyCount(); ++n)
        use(type.property(n));
}

} // namespace

Preferences::Preferences()
{
    forEachChoice([this](const QMetaProperty &choice) {
        m_defaults.insert(QString::fromLatin1(choice.name()), choice.read(this));
    });
    connect(this, &Preferences::changed, this, &Preferences::save);
}

Preferences &Preferences::instance()
{
    static Preferences preferences;
    return preferences;
}

Preferences *Preferences::create(QQmlEngine *, QJSEngine *)
{
    QQmlEngine::setObjectOwnership(&instance(), QQmlEngine::CppOwnership);
    return &instance();
}

void Preferences::keepIn(const QString &file)
{
    m_file.clear();
    QSettings saved(file, QSettings::IniFormat);
    forEachChoice([&](const QMetaProperty &choice) {
        const QVariant value = saved.value(Group + QString::fromLatin1(choice.name()));
        // What a person wrote into the file by hand may make no sense.
        if (QVariant typed = value; value.isValid() && typed.convert(choice.metaType()))
            choice.write(this, typed);
    });
    m_file = file;
}

void Preferences::save() const
{
    if (m_file.isEmpty())
        return;
    QSettings saved(m_file, QSettings::IniFormat);
    forEachChoice([&](const QMetaProperty &choice) {
        const QString name = QString::fromLatin1(choice.name());
        const QVariant value = choice.read(this);
        // Only what differs, so that better defaults reach everyone later.
        if (value == m_defaults[name])
            saved.remove(Group + name);
        else
            saved.setValue(Group + name, value);
    });
}

QString Preferences::folder(const char *choice) const
{
    const QString chosen = property(choice).toString();
    // A drive may have been taken away.
    if (!chosen.isEmpty() && QFileInfo(chosen).isDir())
        return chosen;
    return QStandardPaths::writableLocation(choice == "recordings"_L1 ? QStandardPaths::MoviesLocation
                                                                      : QStandardPaths::DownloadLocation);
}

QString Preferences::place(const QString &choice) const
{
    return QDir::toNativeSeparators(folder(choice.toLatin1().constData()));
}

void Preferences::setFolder(const QString &choice, const QUrl &folder)
{
    if (folder.isLocalFile())
        setProperty(choice.toLatin1().constData(), folder.toLocalFile());
}

void Preferences::reset()
{
    forEachChoice([this](const QMetaProperty &choice) {
        choice.write(this, m_defaults[QString::fromLatin1(choice.name())]);
    });
}
