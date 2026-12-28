#include "SharedModel.h"

#include "ContentText.h"
#include "Looks.h"
#include "PictureProvider.h"
#include "TimeText.h"

#include <QUrl>

using namespace Qt::StringLiterals;

SharedModel::SharedModel(QObject *parent) : QObject(parent)
{
    // Several changes at once, such as a page of older messages, need only one look.
    m_later.setSingleShot(true);
    m_later.setInterval(150);
    connect(&m_later, &QTimer::timeout, this, &SharedModel::load);
}

void SharedModel::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    CoreClient *core = messages ? messages->core() : nullptr;
    if (!core)
        return;
    connect(core, &CoreClient::messagesChanged, this, [this](const QString &account, const QString &key) {
        if (m_messages && account == m_messages->account() && key == m_key)
            m_later.start();
    });
    connect(core, &CoreClient::commandDone, this, [this, core](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        m_request = 0;
        show(errorCode ? QList<MessageRow>() : core->takeShared(request));
    });
    load();
}

void SharedModel::setKey(const QString &key)
{
    if (key == m_key)
        return;
    m_key = key;
    forget();
    emit keyChanged();
}

void SharedModel::setWhat(What what)
{
    if (what == m_what)
        return;
    m_what = what;
    forget();
    emit keyChanged();
}

void SharedModel::setMost(int most)
{
    if (most == m_most)
        return;
    m_most = most;
    load();
    emit keyChanged();
}

void SharedModel::forget()
{
    m_request = 0;
    show({});
    load();
}

void SharedModel::load()
{
    if (!m_messages || !m_messages->core() || m_key.isEmpty())
        return;
    // One more, to know whether there are others.
    m_request = m_messages->core()->loadShared(m_messages->account(), m_key, CoreClient::Shared(m_what), m_most + 1);
}

void SharedModel::show(const QList<MessageRow> &rows)
{
    m_cut = rows.size() > m_most;
    m_rows = rows.first(qMin<qsizetype>(rows.size(), m_most));
    QVariantList items;
    const QDateTime now = QDateTime::currentDateTime();
    for (const MessageRow &row : std::as_const(m_rows)) {
        const Attachment &file = row.attachment;
        QString url = file.url, name = file.name.isEmpty() ? row.body : file.name, detail;
        if (row.kind == MessageKind::File) {
            detail = fileDetail(name, file.size);
        } else if (row.kind == MessageKind::Text) {
            const QList<WebLink> links = linksIn(row.body);
            if (links.isEmpty())
                continue;
            url = links.first().url;
            name = row.body.simplified();
        }
        if (m_what == Links)
            detail = QUrl(url).host();
        const QString picture = file.thumb.isEmpty() && row.kind == MessageKind::Photo ? file.url : file.thumb;
        items.append(QVariantMap{{u"localId"_s, row.localId},
                                 {u"url"_s, url},
                                 {u"source"_s, PictureProvider::source(m_messages->account(), picture)},
                                 {u"film"_s, row.kind == MessageKind::Video || row.kind == MessageKind::Gif},
                                 {u"name"_s, name},
                                 {u"detail"_s, detail},
                                 {u"time"_s, listTime(row.timestamp, now)}});
    }
    m_items = items;
    emit itemsChanged();
}

void SharedModel::saveFile(qint64 localId)
{
    const auto row = std::ranges::find(m_rows, localId, &MessageRow::localId);
    if (row != m_rows.end() && m_messages)
        m_messages->saveFileOf(*row);
}

QVariantMap SharedModel::readable(qint64 localId) const
{
    const auto row = std::ranges::find(m_rows, localId, &MessageRow::localId);
    return row != m_rows.end() ? MessageModel::readableOf(*row) : QVariantMap();
}

QVariantList SharedModel::allPictures() const
{
    QVariantList pictures;
    for (const MessageRow &row : m_rows) {
        if (row.kind == MessageKind::Photo)
            pictures.prepend(QVariantMap{{u"localId"_s, row.localId},
                                         {u"source"_s, PictureProvider::source(m_messages->account(), row.attachment.url)}});
    }
    return pictures;
}
