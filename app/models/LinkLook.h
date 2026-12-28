#pragma once

#include "MessageModel.h"

#include <QTimer>
#include <QVariantMap>

// What is behind the first link of a text that is being written. The service visits the page, never
// this computer.
class LinkLook : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    Q_PROPERTY(QString text READ text WRITE setText NOTIFY textChanged)
    // Nothing is asked for while this is off.
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
    // With `url`, `title`, `description`, `site`, `thumb` and `picture`, or empty.
    Q_PROPERTY(QVariantMap page READ page NOTIFY pageChanged)

public:
    explicit LinkLook(QObject *parent = nullptr);

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QString text() const { return m_text; }
    void setText(const QString &text);
    bool active() const { return m_active; }
    void setActive(bool active);
    QVariantMap page() const { return m_page; }

    // This link is sent without it.
    Q_INVOKABLE void dismiss();

signals:
    void messagesChanged();
    void textChanged();
    void activeChanged();
    void pageChanged();

private:
    void look();
    void show(const QVariantMap &page);

    QPointer<MessageModel> m_messages;
    QTimer m_pause;
    QString m_text;
    QString m_url;
    bool m_active = false;
    quint64 m_request = 0;
    QVariantMap m_page;
};
