#pragma once

#include "MessageModel.h"

#include <QTimer>
#include <QVariantList>

// Pictures, files or links that were sent in a conversation, the newest first. Files and links of a group that only the
// service has are among them, with a negative `localId`.
class SharedModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // The conversation, or empty.
    Q_PROPERTY(QString key READ key WRITE setKey NOTIFY keyChanged)
    Q_PROPERTY(What what READ what WRITE setWhat NOTIFY keyChanged)
    // No more than so many.
    Q_PROPERTY(int most READ most WRITE setMost NOTIFY keyChanged)
    // `localId`, `url`, `source` of a small picture, `film`, `name`, `detail` and `time`.
    Q_PROPERTY(QVariantList items READ items NOTIFY itemsChanged)
    // Whether there are others that are not listed.
    Q_PROPERTY(bool cut READ isCut NOTIFY itemsChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY itemsChanged)

public:
    enum What { Pictures, Files, Links };
    Q_ENUM(What)

    explicit SharedModel(QObject *parent = nullptr);

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QString key() const { return m_key; }
    void setKey(const QString &key);
    What what() const { return m_what; }
    void setWhat(What what);
    int most() const { return m_most; }
    void setMost(int most);
    QVariantList items() const { return m_items; }
    bool isCut() const { return m_cut; }
    bool loading() const { return m_request != 0 || m_later.isActive(); }

    Q_INVOKABLE void saveFile(qint64 localId);
    // As in MessageModel.
    Q_INVOKABLE QVariantMap readable(qint64 localId) const;
    // For a viewer, the oldest first: `localId` and `source` of the pictures without the films.
    Q_INVOKABLE QVariantList allPictures() const;

signals:
    void messagesChanged();
    void keyChanged();
    void itemsChanged();

private:
    void load();
    void forget();
    void show(const QList<MessageRow> &rows);

    QPointer<MessageModel> m_messages;
    QTimer m_later;
    QString m_key;
    What m_what = Pictures;
    int m_most = 6;
    QList<MessageRow> m_rows;
    QVariantList m_items;
    bool m_cut = false;
    quint64 m_request = 0;
};
