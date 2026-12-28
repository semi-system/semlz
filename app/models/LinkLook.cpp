#include "LinkLook.h"

#include "Looks.h"
#include "PictureProvider.h"

using namespace Qt::StringLiterals;

LinkLook::LinkLook(QObject *parent)
    : QObject(parent)
{
    // While an address is being typed, every letter makes another one.
    m_pause.setSingleShot(true);
    m_pause.setInterval(500);
    connect(&m_pause, &QTimer::timeout, this, [this] {
        if (m_messages && m_messages->core())
            m_request = m_messages->core()->previewLink(m_messages->account(), m_url);
    });
}

void LinkLook::setMessages(MessageModel *messages)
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
        const LinkPage page = errorCode ? LinkPage() : m_messages->core()->takeLink(request);
        if (page.title.isEmpty())
            return;
        show({{u"url"_s, page.url},
              {u"title"_s, page.title},
              {u"description"_s, page.description},
              {u"site"_s, page.site},
              {u"thumb"_s, page.picture},
              {u"picture"_s, PictureProvider::source(m_messages->account(), page.picture)}});
    });
}

void LinkLook::setText(const QString &text)
{
    if (text == m_text)
        return;
    m_text = text;
    emit textChanged();
    look();
}

void LinkLook::setActive(bool active)
{
    if (active == m_active)
        return;
    m_active = active;
    emit activeChanged();
    look();
}

void LinkLook::look()
{
    const QList<WebLink> links = m_active ? linksIn(m_text) : QList<WebLink>();
    const QString url = links.isEmpty() ? QString() : links.first().url;
    if (url == m_url)
        return;
    m_url = url;
    m_request = 0; // An answer about another page comes too late.
    show({});
    url.isEmpty() ? m_pause.stop() : m_pause.start();
}

void LinkLook::dismiss()
{
    m_pause.stop();
    m_request = 0;
    show({});
}

void LinkLook::show(const QVariantMap &page)
{
    if (page == m_page)
        return;
    m_page = page;
    emit pageChanged();
}
