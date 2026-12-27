#include "StickerPicker.h"

#include "PictureProvider.h"

using namespace Qt::StringLiterals;

StickerPicker::~StickerPicker()
{
    CoreClient *core = m_messages ? m_messages->core() : nullptr;
    if (!core)
        return;
    core->cancel(m_request);
    core->cancel(m_packRequest);
}

void StickerPicker::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    CoreClient *core = messages ? messages->core() : nullptr;
    if (!core)
        return;
    connect(core, &CoreClient::commandDone, this, [this, core](quint64 request, int errorCode) {
        if (request == m_packRequest) {
            m_packRequest = 0;
            for (const StickerPack &pack : core->takeStickerPacks(request))
                m_packs.append(QVariantMap{{u"id"_s, pack.id},
                                           {u"name"_s, pack.name},
                                           {u"source"_s, PictureProvider::source(m_messages->account(), pack.icon)}});
            emit packsChanged();
        } else if (request == m_request) {
            m_request = 0;
            m_stickers = core->takeStickers(request);
            m_failed = errorCode != 0;
            emit stickersChanged();
        }
    });
    m_packRequest = core->loadStickerPacks(messages->account());
    showRecent();
}

QVariantList StickerPicker::stickers() const
{
    QVariantList list;
    for (const StickerRef &sticker : m_stickers)
        list.append(QVariantMap{{u"source"_s, PictureProvider::source(m_messages->account(), sticker.url)}, {u"strip"_s, PictureProvider::strip(m_messages->account(), sticker.url)}});
    return list;
}

void StickerPicker::load(quint64 request, int pack)
{
    m_messages->core()->cancel(m_request);
    m_request = request;
    m_pack = pack;
    m_failed = false;
    m_stickers.clear();
    emit stickersChanged();
}

void StickerPicker::showRecent()
{
    if (m_messages && m_messages->core())
        load(m_messages->core()->loadRecentStickers(m_messages->account()), 0);
}

void StickerPicker::showPack(int id)
{
    if (m_messages && m_messages->core())
        load(m_messages->core()->loadStickers(m_messages->account(), quint32(id)), id);
}

void StickerPicker::search(const QString &words)
{
    const QString wanted = words.trimmed();
    if (wanted.isEmpty())
        showRecent();
    else if (m_messages && m_messages->core())
        load(m_messages->core()->searchStickers(m_messages->account(), wanted), 0);
}

void StickerPicker::send(int place)
{
    if (m_messages && place >= 0 && place < m_stickers.size())
        m_messages->sendSticker(m_stickers[place]);
}
