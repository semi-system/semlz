#include "GifPicker.h"

#include "Language.h"
#include "PictureProvider.h"

using namespace Qt::StringLiterals;

GifPicker::~GifPicker()
{
    if (!core())
        return;
    core()->cancel(m_request);
    core()->cancel(m_topicsRequest);
}

void GifPicker::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!core())
        return;
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_topicsRequest) {
            m_topicsRequest = 0;
            // Without them there is still the field for words.
            const bool isVietnamese = Language::instance().code() == u"vi";
            for (const GifTopic &topic : core()->takeGifTopics(request))
                m_topics.append(QVariantMap{{u"name"_s, isVietnamese ? topic.name : topic.english}, {u"words"_s, topic.words}});
            emit topicsChanged();
            return;
        }
        if (request != m_request)
            return;
        m_request = 0;
        const GifPage page = core()->takeGifs(request);
        m_more = page.more && !page.gifs.isEmpty();
        m_failed = errorCode != 0;
        for (const GifRef &gif : page.gifs) {
            m_gifs.append(gif);
            const QString still = gif.preview.isEmpty() ? gif.url : gif.preview;
            m_shown.append(QVariantMap{{u"source"_s, PictureProvider::source(m_messages->account(), still)},
                                       {u"url"_s, gif.url},
                                       {u"shape"_s, gif.width && gif.height ? double(gif.width) / gif.height : 1.0}});
        }
        emit gifsChanged();
    });
    search({});
    m_topicsRequest = core()->loadGifTopics(messages->account());
}

void GifPicker::search(const QString &words)
{
    if (!core())
        return;
    core()->cancel(m_request);
    m_words = words.trimmed();
    m_gifs.clear();
    m_shown.clear();
    load();
}

void GifPicker::showMore()
{
    if (core() && m_more && !m_request)
        load();
}

void GifPicker::load()
{
    m_failed = false;
    m_request = core()->loadGifs(m_messages->account(), m_words, quint32(m_gifs.size()));
    emit gifsChanged();
}

void GifPicker::send(int place)
{
    if (m_messages && place >= 0 && place < m_gifs.size())
        m_messages->sendGif(m_gifs[place]);
}
