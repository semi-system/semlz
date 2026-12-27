#include "Language.h"

#include "Preferences.h"

#include <QDesktopServices>
#include <QDir>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlEngine>
#include <QUrl>

using namespace Qt::StringLiterals;

namespace {

const QString Ours = u":/languages"_s;
const QString Last = u"en"_s; // Has every text.
constexpr qint64 LargestFile = 1024 * 1024;
constexpr qsizetype MostFiles = 50;
constexpr qsizetype LongestText = 2000;

QFileInfoList filesIn(const QString &folder)
{
    return QDir(folder).entryInfoList({u"*.json"_s}, QDir::Files, QDir::Name).mid(0, MostFiles);
}

} // namespace

Language::Language()
{
    connect(&Preferences::instance(), &Preferences::changed, this, [this, chosen = Preferences::instance().language()]() mutable {
        if (const QString now = Preferences::instance().language(); now != chosen) {
            chosen = now;
            choose();
        }
    });
    reload();
}

Language &Language::instance()
{
    static Language language;
    return language;
}

Language *Language::create(QQmlEngine *, QJSEngine *)
{
    QQmlEngine::setObjectOwnership(&instance(), QQmlEngine::CppOwnership);
    return &instance();
}

void Language::lookIn(const QString &folder)
{
    m_folder = folder;
    reload();
}

void Language::reload()
{
    m_files.clear();
    m_order.clear();
    m_unusable.clear();
    for (const QFileInfo &file : filesIn(Ours))
        read(file.filePath(), true);
    if (!m_folder.isEmpty()) {
        for (const QFileInfo &file : filesIn(m_folder))
            read(file.filePath(), false);
    }
    emit availableChanged();
    choose();
}

void Language::read(const QString &path, bool ours)
{
    QFile source(path);
    const QString fileName = QFileInfo(path).fileName();
    if (source.size() > LargestFile || !source.open(QIODevice::ReadOnly)) {
        m_unusable.append(fileName);
        return;
    }
    const QByteArray json = source.readAll();
    QJsonParseError error;
    const QJsonObject root = QJsonDocument::fromJson(json, &error).object();
    const QString code = root[u"code"].toString().trimmed();
    if (error.error != QJsonParseError::NoError || code.isEmpty() || !root[u"texts"].isObject()) {
        const qsizetype line = error.error ? json.first(std::min<qsizetype>(error.offset, json.size())).count('\n') + 1 : 1;
        m_unusable.append(fileName + u':' + QString::number(line));
        return;
    }
    // Who only wants to change some of our words names our code and those words.
    File &file = m_files[code];
    if (const QString name = root[u"name"].toString().simplified().left(60); !name.isEmpty())
        file.name = name;
    else if (file.name.isEmpty())
        file.name = code;
    if (const QString fallback = root[u"fallback"].toString(); !fallback.isEmpty())
        file.fallback = fallback;
    const QJsonObject texts = root[u"texts"].toObject();
    for (auto text = texts.begin(); text != texts.end(); ++text) {
        const QString value = text->toString();
        // Marks could make the application load something from elsewhere.
        if (!value.isEmpty() && value.size() <= LongestText && (ours || !value.contains(u'<')))
            file.texts.insert(text.key(), value);
    }
    if (!m_order.contains(code))
        m_order.append(code);
}

void Language::choose()
{
    const QString chosen = Preferences::instance().language();
    m_code = m_files.contains(chosen) ? chosen : bestOf(QLocale::system().uiLanguages(), m_order);
    m_texts.clear();
    QStringList chain;
    for (QString code = m_code; m_files.contains(code) && !chain.contains(code); code = m_files[code].fallback)
        chain.append(code);
    if (!chain.contains(Last))
        chain.append(Last);
    for (const QString &code : std::as_const(chain)) {
        const QHash<QString, QString> &texts = m_files[code].texts;
        for (auto text = texts.begin(); text != texts.end(); ++text) {
            if (!m_texts.contains(text.key()))
                m_texts.insert(text.key(), *text);
        }
    }
    m_locale = QLocale(Last);
    for (const QString &code : std::as_const(chain)) {
        const QLocale locale(QString(code).replace(u'-', u'_'));
        if (locale.language() != QLocale::C) {
            m_locale = locale;
            break;
        }
    }
    ++m_revision;
    emit changed();
}

QString Language::bestOf(const QStringList &wanted, const QStringList &have)
{
    const auto root = [](const QString &code) { return code.section(u'-', 0, 0).toLower(); };
    for (const QString &want : wanted) {
        for (const QString &code : have) {
            if (code.compare(want, Qt::CaseInsensitive) == 0)
                return code;
        }
        for (const QString &code : have) {
            if (root(code) == root(want))
                return code;
        }
    }
    return Last;
}

QVariantList Language::available() const
{
    QVariantList list;
    for (const QString &code : m_order)
        list.append(QVariantMap{{u"code"_s, code}, {u"name"_s, m_files[code].name}});
    return list;
}

QString Language::text(const QString &key, const QVariantMap &values) const
{
    const auto count = values.constFind(u"count"_s);
    auto found = m_texts.constFind(key);
    if (count != values.constEnd() && found == m_texts.constEnd()) {
        if (count->toDouble() == 1)
            found = m_texts.constFind(key + u".one");
        if (found == m_texts.constEnd())
            found = m_texts.constFind(key + u".other");
    }
    if (found == m_texts.constEnd())
        return key;
    // In one go, so that braces inside a value stay what they are.
    const QString &pattern = *found;
    QString result;
    qsizetype from = 0;
    for (qsizetype open = pattern.indexOf(u'{'); open >= 0; open = pattern.indexOf(u'{', open + 1)) {
        const qsizetype close = pattern.indexOf(u'}', open);
        if (close < 0)
            break;
        const QString name = pattern.sliced(open + 1, close - open - 1);
        const auto value = values.constFind(name);
        const bool app = name == u"app";
        if (value == values.constEnd() && !app)
            continue;
        // Other numbers are codes, which are not to be changed. A count may also be "100+".
        const bool number = name == u"count" && value->typeId() != QMetaType::QString;
        result += QStringView(pattern).sliced(from, open - from);
        result += app      ? QGuiApplication::applicationDisplayName()
                  : number ? m_locale.toString(value->toLongLong())
                           : value->toString();
        from = close + 1;
        open = close;
    }
    return result + QStringView(pattern).sliced(from);
}

bool Language::writeSamples() const
{
    if (m_folder.isEmpty() || !QDir().mkpath(m_folder))
        return false;
    for (const QFileInfo &file : filesIn(Ours)) {
        // Another ending, so that they are not taken for the person's own.
        const QString sample = QDir(m_folder).filePath(file.fileName() + u".sample");
        QFile::remove(sample);
        if (!QFile::copy(file.filePath(), sample))
            return false;
        QFile::setPermissions(sample, QFile::ReadOwner | QFile::WriteOwner);
    }
    return true;
}

void Language::openFolder() const
{
    if (writeSamples())
        QDesktopServices::openUrl(QUrl::fromLocalFile(m_folder));
}
