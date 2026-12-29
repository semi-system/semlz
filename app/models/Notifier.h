#pragma once

#include "CoreClient.h"

#include <QHash>
#include <QImage>
#include <QPointer>
#include <QTimer>

// Decides what deserves a notification: messages that arrived in a conversation nobody is looking at,
// in any account.
class Notifier : public QObject
{
    Q_OBJECT
public:
    explicit Notifier(CoreClient *core, QObject *parent = nullptr);

    // The conversation in front of someone's eyes, or empty.
    void setInSight(const QString &account, const QString &conversationKey);
    // Of all accounts.
    int unread() const;

signals:
    // The latest message, and the conversation it is in. `others` counts further ones that came with it.
    // `face` is the picture of the group or of whoever wrote.
    // Of a hidden conversation it says nothing: the title is empty, and there is no picture.
    void arrived(const QString &account, const QString &conversationKey, const QString &title,
                 const QString &text, int others, const QImage &face);
    void unreadChanged();

private:
    void look(const QString &account);
    void tell();
    // Without a picture it gets the first letter.
    void send(const QImage &face);

    struct Known
    {
        quint32 unread = 0;
        qint64 timestamp = 0;
        qint64 mutedUntil = 0;
        bool hidden = false;
    };
    struct News
    {
        QString account;
        ConversationRow row;
    };
    // Waits for its picture.
    struct Ready
    {
        QString account;
        QString key;
        QString title;
        QString text;
        int others = 0;
        quint64 request = 0; // for the picture, or 0 if nothing waits
    };
    QPointer<CoreClient> m_core;
    Ready m_ready;
    QTimer m_patience;
    QHash<QString, QHash<QString, Known>> m_known;
    QList<News> m_news;
    QTimer m_together;
    QString m_account;
    QString m_key;
};
