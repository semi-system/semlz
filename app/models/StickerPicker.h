#pragma once

#include "MessageModel.h"

#include <QVariantList>

// What the sticker panel shows. Exists only while the panel is open; the engine remembers the lists.
class StickerPicker : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    // Where stickers go.
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // `id`, `name` and `source` of every pack, one's own first.
    Q_PROPERTY(QVariantList packs READ packs NOTIFY packsChanged)
    // The chosen pack, or 0 for the recent ones or what was searched for.
    Q_PROPERTY(int pack READ pack NOTIFY stickersChanged)
    // `source` of every sticker.
    Q_PROPERTY(QVariantList stickers READ stickers NOTIFY stickersChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY stickersChanged)
    Q_PROPERTY(bool failed READ failed NOTIFY stickersChanged)

public:
    using QObject::QObject;
    ~StickerPicker() override;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QVariantList packs() const { return m_packs; }
    int pack() const { return m_pack; }
    QVariantList stickers() const;
    bool loading() const { return m_request != 0; }
    bool failed() const { return m_failed; }

    Q_INVOKABLE void showRecent();
    Q_INVOKABLE void showPack(int id);
    // Without words, the recent ones.
    Q_INVOKABLE void search(const QString &words);
    Q_INVOKABLE void send(int place);

signals:
    void messagesChanged();
    void packsChanged();
    void stickersChanged();

private:
    void load(quint64 request, int pack);

    QPointer<MessageModel> m_messages;
    QVariantList m_packs;
    QList<StickerRef> m_stickers;
    quint64 m_packRequest = 0;
    quint64 m_request = 0;
    int m_pack = 0;
    bool m_failed = false;
};
