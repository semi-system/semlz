#include "Credits.h"

#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

using namespace Qt::StringLiterals;

Credits::Credits(QObject *parent) : QAbstractListModel(parent)
{
    QFile file(u":/credits/credits.json"_s);
    if (!file.open(QIODevice::ReadOnly))
        return;
    const QJsonObject all = QJsonDocument::fromJson(file.readAll()).object();
    for (const QJsonValue &text : all[u"texts"].toArray())
        m_texts.append(text.toString());
    for (const QJsonValue &value : all[u"libraries"].toArray()) {
        const QJsonObject row = value.toObject();
        m_rows.append({.name = row[u"name"].toString(), .version = row[u"version"].toString(), .licence = row[u"licence"].toString(),
                       .url = row[u"url"].toString(), .text = row[u"text"].toInt()});
    }
}

QVariant Credits::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const Row &row = m_rows[index.row()];
    switch (role) {
    case NameRole:
        return row.name;
    case VersionRole:
        return row.version;
    case LicenceRole:
        return row.licence;
    case UrlRole:
        return row.url;
    default:
        return {};
    }
}

QHash<int, QByteArray> Credits::roleNames() const
{
    return {{NameRole, "name"}, {VersionRole, "version"}, {LicenceRole, "licence"}, {UrlRole, "url"}};
}

QString Credits::text(int row) const
{
    return row >= 0 && row < m_rows.size() ? m_texts.value(m_rows[row].text) : QString();
}
