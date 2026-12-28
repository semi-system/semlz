#include "StickerHints.h"

#include "PictureProvider.h"

using namespace Qt::StringLiterals;

// No greeting is longer.
constexpr qsizetype LONGEST = 40;

StickerHints::StickerHints(QObject *parent)
    : QObject(parent)
{
    m_pause.setSingleShot(true);
    m_pause.setInterval(300);
    connect(&m_pause, &QTimer::timeout, this, [this] {
        if (m_messages && m_messages->core())
            m_request = m_messages->core()->suggestStickers(m_messages->account(), m_words);
    });
}

void StickerHints::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!messages || !messages->core())
        return;
    connect(messages->core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        m_request = 0;
        // Nobody has asked for these, so nobody is told of a failure.
        show(errorCode ? QList<StickerRef>() : m_messages->core()->takeStickers(request));
    });
}

void StickerHints::setText(const QString &text)
{
    if (text == m_text)
        return;
    m_text = text;
    emit textChanged();
    look();
}

void StickerHints::setActive(bool active)
{
    if (active == m_active)
        return;
    m_active = active;
    emit activeChanged();
    look();
}

void StickerHints::look()
{
    QString words = m_active && m_text.size() <= LONGEST ? m_text.simplified().toLower() : QString();
    if (words.size() < 2)
        words.clear();
    if (words == m_words)
        return;
    m_words = words;
    m_request = 0; // An answer about other words comes too late.
    show({});
    words.isEmpty() ? m_pause.stop() : m_pause.start();
}

void StickerHints::show(const QList<StickerRef> &stickers)
{
    if (m_stickers.isEmpty() && stickers.isEmpty())
        return;
    m_stickers = stickers;
    emit stickersChanged();
}

QVariantList StickerHints::stickers() const
{
    QVariantList list;
    for (const StickerRef &sticker : m_stickers)
        list.append(QVariantMap{{u"source"_s, PictureProvider::source(m_messages->account(), sticker.url)}});
    return list;
}

void StickerHints::send(int place)
{
    if (m_messages && place >= 0 && place < m_stickers.size())
        m_messages->sendSticker(m_stickers[place]);
    dismiss();
}

void StickerHints::dismiss()
{
    m_pause.stop();
    m_request = 0;
    show({});
}
