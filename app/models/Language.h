#pragma once

#include <QHash>
#include <QLocale>
#include <QObject>
#include <QStringList>
#include <QVariantMap>
#include <QtQmlIntegration/qqmlintegration.h>

class QJSEngine;
class QQmlEngine;

// The texts of the interface in the language that was chosen, from JSON files. What a file looks like
// is in docs/languages.md. QML asks through Words, which also follows a change of language.
class Language : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(QString code READ code NOTIFY changed)
    // As { code, name }, ours first.
    Q_PROPERTY(QVariantList available READ available NOTIFY availableChanged)
    // Files in the person's folder that cannot be used, as "name:line".
    Q_PROPERTY(QStringList unusable READ unusable NOTIFY availableChanged)
    // Goes up with every change.
    Q_PROPERTY(int revision READ revision NOTIFY changed)

public:
    static Language &instance();
    static Language *create(QQmlEngine *, QJSEngine *);

    // Files that people have made. They may replace ours, or be further languages.
    void lookIn(const QString &folder);
    // Reads the files again.
    Q_INVOKABLE void reload();
    // Shows the folder, with our own files in it as samples.
    Q_INVOKABLE void openFolder() const;
    bool writeSamples() const;

    // `{name}` in a text is replaced by the value of that name, and `{app}` by the application's.
    // With a `count` the text is at `key.one` or `key.other`. A text that is missing is its key.
    Q_INVOKABLE QString text(const QString &key, const QVariantMap &values = {}) const;

    QString code() const { return m_code; }
    // For numbers and dates.
    const QLocale &locale() const { return m_locale; }
    QVariantList available() const;
    QStringList unusable() const { return m_unusable; }
    int revision() const { return m_revision; }

    // The best of `have` for someone who reads `wanted`, best first, both as in "vi" or "pt-BR".
    static QString bestOf(const QStringList &wanted, const QStringList &have);

signals:
    void changed();
    void availableChanged();

private:
    struct File
    {
        QString name;
        QString fallback;
        QHash<QString, QString> texts;
    };

    Language();
    void read(const QString &path, bool ours);
    void choose();

    QHash<QString, File> m_files;
    QStringList m_order;
    QStringList m_unusable;
    QHash<QString, QString> m_texts;
    QString m_folder;
    QString m_code;
    QLocale m_locale;
    int m_revision = 0;
};

inline QString words(const QString &key, const QVariantMap &values = {})
{
    return Language::instance().text(key, values);
}
