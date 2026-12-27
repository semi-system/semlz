#pragma once

#include "MessageModel.h"

#include <QVariantList>

// Texts that the user has prepared, the same on all devices.
class QuickMessages : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // Each with `id`, `keyword` and `text`.
    Q_PROPERTY(QVariantList all READ all NOTIFY allChanged)
    // A change is under way.
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)

public:
    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QVariantList all() const { return m_all; }
    bool busy() const { return m_change != 0; }

    // Asks the service, unless it has told already.
    Q_INVOKABLE void load();
    // Those whose word begins like this, whatever the accents.
    Q_INVOKABLE QVariantList matching(const QString &beginning) const;
    // A new one if `id` is 0. Ends with `saved` or `failed`.
    Q_INVOKABLE void save(qint64 id, const QString &keyword, const QString &text);
    Q_INVOKABLE void remove(qint64 id);

signals:
    void messagesChanged();
    void allChanged();
    void busyChanged();
    void saved();
    void failed();

private:
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }
    void change(quint64 request);

    QPointer<MessageModel> m_messages;
    QVariantList m_all;
    bool m_known = false;
    quint64 m_request = 0;
    quint64 m_change = 0;
};
