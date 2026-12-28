#pragma once

#include "MessageModel.h"

#include <QTimer>
#include <QVariantList>

// Stickers that could be sent instead of the few words that are being written. The words are compared on this computer. Only
// if they are among those that the service has stickers for, it is asked for them.
class StickerHints : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    Q_PROPERTY(QString text READ text WRITE setText NOTIFY textChanged)
    // Nothing is looked for while this is off.
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)
    // Each with its `source`.
    Q_PROPERTY(QVariantList stickers READ stickers NOTIFY stickersChanged)

public:
    explicit StickerHints(QObject *parent = nullptr);

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QString text() const { return m_text; }
    void setText(const QString &text);
    bool active() const { return m_active; }
    void setActive(bool active);
    QVariantList stickers() const;

    Q_INVOKABLE void send(int place);
    // Until something else is written.
    Q_INVOKABLE void dismiss();

signals:
    void messagesChanged();
    void textChanged();
    void activeChanged();
    void stickersChanged();

private:
    void look();
    void show(const QList<StickerRef> &stickers);

    QPointer<MessageModel> m_messages;
    QTimer m_pause;
    QString m_text;
    QString m_words;
    bool m_active = false;
    quint64 m_request = 0;
    QList<StickerRef> m_stickers;
};
