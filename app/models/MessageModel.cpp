#include "MessageModel.h"

#include "ContentText.h"
#include "PictureProvider.h"
#include "TimeText.h"

#include <QClipboard>
#include <QDesktopServices>
#include <QFileInfo>
#include <QDir>
#include <QGuiApplication>
#include <QImage>
#include <QMimeData>
#include <QStandardPaths>
#include <QUrl>

#include <algorithm>

using namespace Qt::StringLiterals;

// Messages further apart than this do not belong together.
static constexpr qint64 GroupGapMs = 5 * 60 * 1000;

MessageModel::MessageModel(CoreClient *core, QObject *parent) : RowModel(parent), m_core(core)
{
    if (!core)
        return;
    connect(core, &CoreClient::messagesChanged, this,
            [this](const QString &account, const QString &key) {
                if (account != m_account || key != m_conversationKey)
                    return;
                setRows(m_core->messageWindow(account, key));
                markRead();
            });
    connect(core, &CoreClient::sendingChanged, this, [this](const QString &account) {
        if (account != m_account)
            return;
        for (qsizetype row = 0; row < m_rows.size(); ++row) {
            if (m_rows[row].state == MessageRow::Sending && m_rows[row].kind != MessageKind::Text)
                emit dataChanged(index(int(row)), index(int(row)), {ProgressRole});
        }
    });
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (const auto action = m_actions.constFind(request); action != m_actions.constEnd()) {
            const Action what = *action;
            m_actions.erase(action);
            if (errorCode)
                emit actionFailed(what);
            else if (what == Saving)
                emit fileSaved(m_core->takePath(request));
        }
        if (const Sending sent = m_sending.take(request); errorCode && !sent.text.isEmpty()) {
            keepDraft(sent.conversation, joined(sent.text, draft(sent.conversation)));
            emit sendFailed(sent.conversation, sent.text);
        }
        if (request != m_loading)
            return;
        // A load that brought nothing means there is nothing more in that direction.
        if (!m_changedWhileLoading && m_direction == Direction::Older)
            m_atOldest = true;
        if (!m_changedWhileLoading && m_direction == Direction::Newer && !m_atNewest) {
            m_atNewest = true;
            setRows(m_core->messageWindow(m_account, m_conversationKey));
        }
        setLoading(0);
    });
}

void MessageModel::setAccount(const QString &account)
{
    if (account == m_account)
        return;
    m_account = account;
    m_conversationKey.clear();
    emit accountChanged();
    emit conversationKeyChanged();
    open();
}

void MessageModel::setConversationKey(const QString &key)
{
    if (key == m_conversationKey)
        return;
    m_conversationKey = key;
    emit conversationKeyChanged();
    open();
}

void MessageModel::open()
{
    clearRows(m_rows);
    m_revealed.clear();
    m_direction = Direction::None;
    m_atOldest = false;
    m_atNewest = true;
    const bool chosen = m_core && !m_account.isEmpty() && !m_conversationKey.isEmpty();
    setLoading(chosen ? m_core->openConversation(m_account, m_conversationKey) : 0);
}

void MessageModel::setReading(bool reading)
{
    if (reading == m_reading)
        return;
    m_reading = reading;
    emit readingChanged();
    markRead();
}

void MessageModel::markRead()
{
    if (m_core && m_reading && !m_rows.isEmpty())
        m_core->markRead(m_account, m_conversationKey);
}

void MessageModel::send(const QString &text, qint64 replyTo)
{
    const QString trimmed = text.trimmed();
    if (m_core && !trimmed.isEmpty() && !m_conversationKey.isEmpty())
        m_sending.insert(m_core->sendText(m_account, m_conversationKey, trimmed, replyTo), {draftName(), trimmed});
}

QString MessageModel::draftName() const
{
    return m_conversationKey.isEmpty() ? QString() : m_account + u' ' + m_conversationKey;
}

void MessageModel::keepDraft(const QString &name, const QString &text)
{
    if (name.isEmpty())
        return;
    if (text.isEmpty())
        m_drafts.remove(name);
    else
        m_drafts.insert(name, text);
}

QString MessageModel::joined(const QString &returned, const QString &typed)
{
    return typed.isEmpty() ? returned : returned + u'\n' + typed;
}

void MessageModel::retry(qint64 localId)
{
    if (m_core)
        m_core->retrySend(m_account, localId);
}

void MessageModel::sendSticker(const StickerRef &sticker)
{
    if (m_core && !m_conversationKey.isEmpty())
        m_core->sendSticker(m_account, m_conversationKey, sticker);
}

void MessageModel::sendFiles(const QStringList &paths, const QString &words)
{
    if (m_core && !m_conversationKey.isEmpty() && !paths.isEmpty())
        m_actions.insert(m_core->sendFiles(m_account, m_conversationKey, paths, words), SendingFiles);
}

QVariantList MessageModel::describeFiles(const QList<QUrl> &urls) const
{
    static const QSet<QString> pictures{u"jpg"_s, u"jpeg"_s, u"png"_s, u"webp"_s};
    QVariantList files;
    for (const QUrl &url : urls) {
        const QFileInfo file(url.toLocalFile());
        if (!url.isLocalFile() || !file.isFile())
            continue;
        files.append(QVariantMap{{u"path"_s, file.absoluteFilePath()},
                                 {u"name"_s, file.fileName()},
                                 {u"detail"_s, fileDetail(file.fileName(), quint64(file.size()))},
                                 {u"picture"_s, pictures.contains(file.suffix().toLower())},
                                 {u"source"_s, PictureProvider::source(m_account, url.toString(QUrl::FullyEncoded))}});
    }
    return files;
}

QList<QUrl> MessageModel::copiedFiles()
{
    const QMimeData *copied = QGuiApplication::clipboard()->mimeData();
    if (!copied)
        return {};
    if (copied->hasUrls()) {
        QList<QUrl> urls = copied->urls();
        urls.removeIf([](const QUrl &url) { return !url.isLocalFile(); });
        return urls;
    }
    // Text comes first: some programs add a picture of it.
    if (!copied->hasImage() || copied->hasText())
        return {};
    const auto image = qvariant_cast<QImage>(copied->imageData());
    // Kept for a while, because sending may have to be tried again.
    const QDir folder(QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + u"/copied"_s);
    folder.mkpath(u"."_s);
    const QDateTime now = QDateTime::currentDateTime();
    for (const QFileInfo &old : folder.entryInfoList(QDir::Files)) {
        if (old.lastModified().daysTo(now) > 7)
            QFile::remove(old.filePath());
    }
    const QString path = folder.filePath(now.toString(u"'Ảnh' yyyy-MM-dd HH-mm-ss-zzz'.png'"_s));
    return !image.isNull() && image.save(path) ? QList<QUrl>{QUrl::fromLocalFile(path)} : QList<QUrl>{};
}

void MessageModel::stopSending(qint64 localId)
{
    if (m_core)
        m_core->cancelSending(m_account, localId);
}

void MessageModel::react(qint64 localId, const QString &icon)
{
    const MessageRow *row = find(localId);
    if (!m_core || !row)
        return;
    const auto same = std::ranges::find(row->reactions, icon, &Reaction::icon);
    const bool again = same != row->reactions.end() && same->mine;
    m_actions.insert(m_core->react(m_account, localId, again ? QString() : icon), Reacting);
}

void MessageModel::recall(qint64 localId)
{
    if (m_core)
        m_actions.insert(m_core->recall(m_account, localId), Recalling);
}

void MessageModel::hide(qint64 localId)
{
    if (m_core)
        m_actions.insert(m_core->hide(m_account, localId), Hiding);
}

void MessageModel::copy(qint64 localId) const
{
    const MessageRow *row = find(localId);
    if (row && !row->body.isEmpty() && (!row->recalled || isRevealed(*row)))
        QGuiApplication::clipboard()->setText(row->body);
}

QVariantMap MessageModel::quoted(qint64 localId) const
{
    const MessageRow *row = find(localId);
    if (!row)
        return {};
    return {{u"localId"_s, localId},
            {u"name"_s, row->outgoing ? u"chính mình"_s : row->senderName},
            {u"text"_s, contentText(row->kind, row->body).simplified()}};
}

const MessageRow *MessageModel::find(qint64 localId) const
{
    for (const Shown &row : m_rows) {
        if (row.localId == localId)
            return &row;
        const auto part = std::ranges::find(row.album, localId, &MessageRow::localId);
        if (part != row.album.end())
            return &*part;
    }
    return nullptr;
}

// Something was said, whether in words or not.
static bool hasContent(const MessageRow &row)
{
    return !row.body.isEmpty() || row.kind != MessageKind::Text;
}

bool MessageModel::isRevealed(const MessageRow &row) const
{
    return hasContent(row) && m_revealed.contains(row.localId);
}

// What stands in the bubble. Files and links have a card of their own.
QString MessageModel::textOf(const MessageRow &row) const
{
    if (row.recalled && !isRevealed(row))
        return RecalledText;
    switch (row.kind) {
    case MessageKind::File:
    case MessageKind::Voice:
    case MessageKind::Sticker:
    case MessageKind::Gif:
        return {};
    case MessageKind::Photo:
    case MessageKind::Video:
        return row.body;
    default:
        return contentText(row.kind, row.body);
    }
}

void MessageModel::reveal(qint64 localId, bool shown)
{
    const int row = rowOf(localId);
    if (row < 0 || shown == m_revealed.contains(localId))
        return;
    emit aboutToUpdate();
    if (shown)
        m_revealed.insert(localId);
    else
        m_revealed.remove(localId);
    emit dataChanged(index(row), index(row), {BodyRole, RevealedRole});
    emit updated();
}

void MessageModel::loadOlder()

{
    if (!m_core || loading() || m_rows.isEmpty() || m_atOldest)
        return;
    m_direction = Direction::Older;
    m_changedWhileLoading = false;
    setLoading(m_core->loadOlder(m_account, m_conversationKey));
}

void MessageModel::loadNewer()
{
    if (!m_core || loading() || m_rows.isEmpty() || m_atNewest)
        return;
    m_direction = Direction::Newer;
    m_changedWhileLoading = false;
    setLoading(m_core->loadNewer(m_account, m_conversationKey));
}

bool MessageModel::showNewest()
{
    if (!m_core || m_atNewest || m_rows.isEmpty())
        return false;
    m_direction = Direction::None;
    m_reopened = true;
    setLoading(m_core->openConversation(m_account, m_conversationKey));
    return true;
}

void MessageModel::setLoading(quint64 request)
{
    const bool changed = (request != 0) != loading();
    m_loading = request;
    if (changed)
        emit loadingChanged();
}

void MessageModel::setRows(const QList<MessageRow> &oldestFirst)
{
    m_changedWhileLoading = true;
    emit aboutToUpdate();
    if (std::exchange(m_reopened, false)) {
        m_atNewest = true;
        m_atOldest = false;
    } else if (!m_rows.isEmpty() && !oldestFirst.isEmpty()) {
        // Rows that left the window can be loaded again.
        const auto holds = [&](const MessageRow &row) {
            return std::ranges::find(oldestFirst, row.localId, &MessageRow::localId) != oldestFirst.end();
        };
        m_atNewest = m_atNewest && holds(m_rows.first());
        m_atOldest = m_atOldest && holds(m_rows.last().album.isEmpty() ? m_rows.last() : m_rows.last().album.first());
    }
    QList<Shown> newestFirst = joined(oldestFirst);
    std::reverse(newestFirst.begin(), newestFirst.end());
    // How the last loaded row looks depends on the next one, which will be known when it arrives.
    // Showing it before would move everything above it then.
    if (!m_atNewest && newestFirst.size() > 1)
        newestFirst.removeFirst();
    replaceRows(m_rows, newestFirst, [](const Shown &row) { return row.localId; });
    announcePlaces();
    emit updated();
}

// Pictures of one album that follow each other. One in trouble stays alone, so that it can be repaired.
QList<MessageModel::Shown> MessageModel::joined(const QList<MessageRow> &oldestFirst)
{
    const auto fits = [](const MessageRow &row) {
        return row.kind == MessageKind::Photo && !row.attachment.album.isEmpty() && !row.recalled
            && (row.state == MessageRow::Sent || row.state == MessageRow::Sending);
    };
    QList<Shown> rows;
    rows.reserve(oldestFirst.size());
    for (const MessageRow &row : oldestFirst) {
        const bool more = !rows.isEmpty() && fits(row) && fits(rows.last())
            && rows.last().attachment.album == row.attachment.album && rows.last().senderId == row.senderId
            && rows.last().outgoing == row.outgoing;
        if (!more) {
            rows.append(Shown{row, {}});
            continue;
        }
        QList<MessageRow> album = rows.last().album;
        if (album.isEmpty())
            album.append(rows.last());
        album.append(row);
        // The newest one stands for all, but everything said and done about any of them is shown.
        Shown whole{row, album};
        if (rows.last().state == MessageRow::Sending)
            whole.state = MessageRow::Sending;
        if (whole.body.isEmpty())
            whole.body = rows.last().body;
        for (const Reaction &reaction : std::as_const(rows.last().reactions)) {
                const auto same = std::ranges::find(whole.reactions, reaction.icon, &Reaction::icon);
                if (same == whole.reactions.end()) {
                    whole.reactions.append(reaction);
                } else {
                    same->count += reaction.count;
                    same->mine = same->mine || reaction.mine;
                }
        }
        rows.last() = whole;
    }
    return rows;
}

QVariantMap MessageModel::picture(const MessageRow &row) const
{
    const Attachment &file = row.attachment;
    return {{u"localId"_s, row.localId},
            {u"source"_s, PictureProvider::source(m_account, file.thumb.isEmpty() ? file.url : file.thumb)},
            {u"width"_s, file.width},
            {u"height"_s, file.height}};
}

QVariantList MessageModel::allPictures() const
{
    QVariantList pictures;
    for (const Shown &row : m_rows) {
        const QList<MessageRow> parts = row.album.isEmpty() ? QList<MessageRow>{row} : row.album;
        for (auto part = parts.crbegin(); part != parts.crend(); ++part) {
            if (part->kind == MessageKind::Photo && (!part->recalled || isRevealed(*part)))
                pictures.prepend(QVariantMap{{u"localId"_s, part->localId},
                                             {u"source"_s, PictureProvider::source(m_account, part->attachment.url)}});
        }
    }
    return pictures;
}

void MessageModel::saveFile(qint64 localId)
{
    const MessageRow *row = find(localId);
    if (!m_core || !row || row->attachment.url.isEmpty())
        return;
    QString name = row->attachment.name;
    if (row->kind == MessageKind::Photo) {
        const QString ending = QUrl(row->attachment.url).fileName().section(u'.', -1);
        name = QDateTime::fromMSecsSinceEpoch(row->timestamp).toString(u"'Zalo' yyyy-MM-dd HH-mm-ss"_s) + u'.'
            + (ending.size() > 2 && ending.size() < 5 ? ending : u"jpg"_s);
    }
    const QString folder = QStandardPaths::writableLocation(QStandardPaths::DownloadLocation);
    m_actions.insert(m_core->saveFile(m_account, row->attachment.url, folder, name), Saving);
}

MessageModel::Place MessageModel::placeOf(qsizetype row) const
{
    const auto dayOf = [](const MessageRow &message) {
        return QDateTime::fromMSecsSinceEpoch(message.timestamp).date();
    };
    // Rows are newest first.
    const auto together = [&](qsizetype older, qsizetype newer) {
        if (older >= m_rows.size() || newer < 0)
            return false;
        const MessageRow &a = m_rows[older];
        const MessageRow &b = m_rows[newer];
        return a.outgoing == b.outgoing && a.senderId == b.senderId
            && b.timestamp - a.timestamp < GroupGapMs && dayOf(a) == dayOf(b);
    };
    return {.first = !together(row + 1, row),
            .last = !together(row, row - 1),
            .newDay = row + 1 >= m_rows.size() || dayOf(m_rows[row + 1]) != dayOf(m_rows[row])};
}

// A new neighbour changes how a row looks although the row itself is the same.
void MessageModel::announcePlaces()
{
    QHash<qint64, Place> places;
    places.reserve(m_rows.size());
    for (qsizetype row = 0; row < m_rows.size(); ++row) {
        const Place place = placeOf(row);
        const auto before = m_places.constFind(m_rows[row].localId);
        if (before != m_places.constEnd() && *before != place)
            emit dataChanged(index(int(row)), index(int(row)), {FirstInGroupRole, LastInGroupRole, DayRole});
        places.insert(m_rows[row].localId, place);
    }
    m_places = std::move(places);
}

int MessageModel::rowOf(qint64 localId) const
{
    const auto row = std::ranges::find(m_rows, localId, &MessageRow::localId);
    return row == m_rows.end() ? -1 : int(row - m_rows.begin());
}

int MessageModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant MessageModel::data(const QModelIndex &index, int role) const
{
    const Shown *row = rowAt(m_rows, index);
    if (!row)
        return {};
    switch (role) {
    case LocalIdRole:
        return row->localId;
    case BodyRole:
    case Qt::DisplayRole:
        return textOf(*row);
    case RecalledRole:
        return row->recalled;
    case RevealedRole:
        return isRevealed(*row);
    case RevealableRole:
        return row->recalled && hasContent(*row);
    case SenderNameRole:
        return row->senderName;
    case SenderAvatarRole:
        return PictureProvider::source(m_account, row->senderAvatar);
    case TimestampRole:
        return row->timestamp;
    case TimeRole:
        return messageTime(row->timestamp);
    case OutgoingRole:
        return row->outgoing;
    case StateRole:
        return int(row->state);
    case SupportedRole:
        return row->kind != MessageKind::Unsupported;
    case KindRole:
        return int(row->kind);
    case NameRole:
        return row->kind == MessageKind::Voice ? u"Tin thoại"_s : row->attachment.name;
    case DetailRole:
        switch (row->kind) {
        case MessageKind::File:
            return fileDetail(row->attachment.name, row->attachment.size);
        case MessageKind::Voice:
        case MessageKind::Video:
            return row->attachment.durationMs ? durationText(row->attachment.durationMs) : QString();
        case MessageKind::Link:
            return QUrl(row->attachment.url).host();
        default:
            return QString();
        }
    case UrlRole:
        return row->attachment.url;
    case PicturesRole: {
        QVariantList pictures;
        if (row->kind != MessageKind::Photo && row->kind != MessageKind::Sticker && row->kind != MessageKind::Gif
            && row->kind != MessageKind::Video)
            return pictures;
        for (const MessageRow &part : row->album)
            pictures.append(picture(part));
        if (pictures.isEmpty())
            pictures.append(picture(*row));
        return pictures;
    }
    case QuoteNameRole:
        return row->quote.senderName;
    case QuoteTextRole:
        return row->quote.id.isEmpty() ? QString() : contentText(row->quote.kind, row->quote.text).simplified();
    case ReactionsRole: {
        QVariantList list;
        for (const Reaction &reaction : row->reactions)
            list.append(QVariantMap{{u"icon"_s, reaction.icon},
                                    {u"picture"_s, reactionEmoji(reaction.icon)},
                                    {u"count"_s, reaction.count},
                                    {u"mine"_s, reaction.mine}});
        return list;
    }
    case ProgressRole: {
        if (!m_core || row->state != MessageRow::Sending || row->kind == MessageKind::Text)
            return -1.0;
        // Of an album, the one that is on its way or still waiting.
        for (const MessageRow &part : row->album) {
            if (const double progress = m_core->sendingProgress(m_account, part.localId); progress >= 0)
                return progress;
        }
        return m_core->sendingProgress(m_account, row->localId);
    }
    case OnServerRole:
        return row->onServer;
    case AnswerableRole:
        return row->answerable;
    case FirstInGroupRole:
        return placeOf(index.row()).first;
    case LastInGroupRole:
        return placeOf(index.row()).last;
    case DayRole:
        return placeOf(index.row()).newDay ? dayText(row->timestamp, QDateTime::currentDateTime()) : QString();
    }
    return {};
}

QHash<int, QByteArray> MessageModel::roleNames() const
{
    // `messageState`, because `state` is already a property of every QML item.
    return {{LocalIdRole, "localId"},   {BodyRole, "body"},         {SenderNameRole, "senderName"},
            {SenderAvatarRole, "senderAvatar"},
            {TimestampRole, "timestamp"}, {TimeRole, "time"},       {OutgoingRole, "outgoing"},
            {StateRole, "messageState"}, {SupportedRole, "supported"},
            {FirstInGroupRole, "firstInGroup"}, {LastInGroupRole, "lastInGroup"}, {DayRole, "day"},
            {RecalledRole, "recalled"}, {RevealedRole, "revealed"}, {RevealableRole, "revealable"},
            {KindRole, "kind"},         {NameRole, "attachmentName"}, {DetailRole, "attachmentDetail"},
            {UrlRole, "url"},           {QuoteNameRole, "quoteName"}, {QuoteTextRole, "quoteText"},
            {PicturesRole, "pictures"},   {ReactionsRole, "reactions"}, {ProgressRole, "progress"}, {OnServerRole, "onServer"}, {AnswerableRole, "answerable"}};
}

void MessageModel::openFile(const QString &path)
{
    // Opening a program that a stranger sent would run it.
    static const QSet<QString> harmless{u"pdf"_s, u"txt"_s, u"csv"_s, u"doc"_s, u"docx"_s, u"xls"_s, u"xlsx"_s,
                                        u"ppt"_s, u"pptx"_s, u"odt"_s, u"ods"_s, u"odp"_s, u"jpg"_s, u"jpeg"_s,
                                        u"png"_s, u"gif"_s, u"webp"_s, u"heic"_s, u"bmp"_s, u"mp3"_s, u"m4a"_s,
                                        u"aac"_s, u"wav"_s, u"ogg"_s, u"mp4"_s, u"mov"_s, u"mkv"_s, u"webm"_s,
                                        u"zip"_s, u"rar"_s, u"7z"_s};
    const QFileInfo file(path);
    const bool open = harmless.contains(file.suffix().toLower());
    QDesktopServices::openUrl(QUrl::fromLocalFile(open ? file.filePath() : file.path()));
}
