#pragma once

#include "CoreClient.h"
#include "RowModel.h"

#include <QPointer>
#include <QtQmlIntegration/qqmlintegration.h>

// The conversation list of one account, newest first.
class ConversationModel : public RowModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    Q_PROPERTY(QString account READ account WRITE setAccount NOTIFY accountChanged)

public:
    enum Role { KeyRole = Qt::UserRole, TitleRole, PreviewRole, TimestampRole, TimeRole, UnreadRole };

    explicit ConversationModel(CoreClient *core = nullptr, QObject *parent = nullptr);

    QString account() const { return m_account; }
    void setAccount(const QString &account);

    // Empty for an unknown key as well as for a conversation without a name.
    Q_INVOKABLE QString titleOf(const QString &key) const;

    void setRows(const QList<ConversationRow> &rows);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

signals:
    void accountChanged();

private:
    void refresh();

    QPointer<CoreClient> m_core;
    QList<ConversationRow> m_rows;
    QString m_account;
};
