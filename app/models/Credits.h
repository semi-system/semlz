#pragma once

#include <QAbstractListModel>
#include <QStringList>
#include <QtQmlIntegration/qqmlintegration.h>

// Who has made what the application consists of. Collected by tools/credits.py.
class Credits : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

public:
    enum Role { NameRole = Qt::UserRole, VersionRole, LicenceRole, UrlRole };

    explicit Credits(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = {}) const override { return parent.isValid() ? 0 : int(m_rows.size()); }
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    // The licence in full.
    Q_INVOKABLE QString text(int row) const;

private:
    struct Row
    {
        QString name;
        QString version;
        QString licence;
        QString url;
        int text = 0;
    };
    QList<Row> m_rows;
    QStringList m_texts;
};
