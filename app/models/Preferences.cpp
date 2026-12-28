#include "Preferences.h"

#include <QDir>
#include <QFileInfo>
#include <QMetaProperty>
#include <QQmlEngine>
#include <QSet>
#include <QSettings>
#include <QStandardPaths>
#include <QUrl>

using namespace Qt::StringLiterals;

namespace {

const QString Group = u"choices/"_s;

// About people and what they learn of us. The others are about this computer and its one window.
bool isOwn(const QString &choice)
{
    static const QSet<QString> own{u"notify"_s,       u"notifyContent"_s,   u"tellSeen"_s,    u"tellTyping"_s, u"showPresence"_s, u"recalled"_s,
                                   u"showRemoved"_s,  u"previewLinks"_s,    u"suggestStickers"_s, u"recentFaces"_s, u"readPictures"_s,
                                   u"encryption"_s,   u"downloads"_s,       u"recordings"_s,  u"knowsTaping"_s,
                                   u"takeCalls"_s,    u"fetchAhead"_s};
    return own.contains(choice);
}

// What a person wrote into the file by hand may make no sense.
QVariant read(const QSettings &saved, const QMetaProperty &choice, const QVariant &otherwise)
{
    QVariant value = saved.value(Group + QString::fromLatin1(choice.name()));
    return value.isValid() && value.convert(choice.metaType()) ? value : otherwise;
}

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
    m_account.clear();
    if (file.isEmpty())
        return;
    const QSettings saved(file, QSettings::IniFormat);
    forEachChoice([&](const QMetaProperty &choice) {
        const QString name = QString::fromLatin1(choice.name());
        const QVariant value = read(saved, choice, m_defaults[name]);
        if (isOwn(name))
            m_forEveryone[name] = value;
        choice.write(this, value);
    });
    m_file = file;
}

QString Preferences::fileOf(const QString &account) const
{
    return QFileInfo(m_file).dir().filePath(u"accounts/%1/interface.ini"_s.arg(account));
}

void Preferences::useAccount(const QString &account)
{
    if (m_file.isEmpty() || account == m_account)
        return;
    const QString file = std::exchange(m_file, {}); // Nothing is saved meanwhile.
    m_account = account;
    forEachChoice([&](const QMetaProperty &choice) {
        if (const QString name = QString::fromLatin1(choice.name()); isOwn(name)) {
            m_file = file;
            const QVariant value = choiceOf(account, choice.name());
            m_file.clear();
            choice.write(this, value);
        }
    });
    m_file = file;
}

QVariant Preferences::choiceOf(const QString &account, const char *choice) const
{
    const QString name = QString::fromLatin1(choice);
    if (m_file.isEmpty() || !isOwn(name))
        return property(choice);
    const QVariant forEveryone = m_forEveryone[name];
    if (account.isEmpty())
        return forEveryone;
    return read(QSettings(fileOf(account), QSettings::IniFormat), metaObject()->property(metaObject()->indexOfProperty(choice)), forEveryone);
}

void Preferences::save()
{
    if (m_file.isEmpty())
        return;
    QSettings saved(m_file, QSettings::IniFormat);
    // Not for one whose folder is gone: it would come back.
    const bool hasAccount = !m_account.isEmpty() && QFileInfo(fileOf(m_account)).dir().exists();
    QSettings own(hasAccount ? fileOf(m_account) : QString(), QSettings::IniFormat);
    forEachChoice([&](const QMetaProperty &choice) {
        const QString name = QString::fromLatin1(choice.name());
        const bool ofAccount = !m_account.isEmpty() && isOwn(name);
        if (ofAccount && !hasAccount)
            return;
        const QVariant value = choice.read(this);
        QSettings &file = ofAccount ? own : saved;
        // Only what differs, so that better defaults reach everyone later.
        if (value == (ofAccount ? m_forEveryone : m_defaults)[name])
            file.remove(Group + name);
        else
            file.setValue(Group + name, value);
        if (isOwn(name) && !ofAccount)
            m_forEveryone[name] = value;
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
