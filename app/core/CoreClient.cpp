#include "CoreClient.h"

#include "UiWaker.h"
#include "im_bridge_cxx/lib.h"
#include "rust/cxx.h"

#include <QDebug>

#include <optional>

namespace ffi = im::ffi;

namespace {

QString toQt(const rust::String &text)
{
    return QString::fromUtf8(text.data(), qsizetype(text.size()));
}

// Keeps the UTF-8 bytes alive for the duration of a call.
class Utf8
{
public:
    explicit Utf8(const QString &text) : m_bytes(text.toUtf8()) {}
    operator rust::Str() const { return {m_bytes.constData(), size_t(m_bytes.size())}; }

private:
    QByteArray m_bytes;
};

MessageRow::State toQt(ffi::MessageState state)
{
    switch (state) {
    case ffi::MessageState::Sending:
        return MessageRow::Sending;
    case ffi::MessageState::Sent:
        return MessageRow::Sent;
    case ffi::MessageState::Failed:
        return MessageRow::Failed;
    case ffi::MessageState::Uncertain:
        return MessageRow::Uncertain;
    }
    Q_UNREACHABLE_RETURN(MessageRow::Uncertain);
}

// Checked against the engine's list here, so that the rest of the application can rely on it.
MessageKind toQt(ffi::MessageKind kind)
{
    switch (kind) {
    case ffi::MessageKind::Text:
        return MessageKind::Text;
    case ffi::MessageKind::Unsupported:
        return MessageKind::Unsupported;
    case ffi::MessageKind::Photo:
        return MessageKind::Photo;
    case ffi::MessageKind::Sticker:
        return MessageKind::Sticker;
    case ffi::MessageKind::File:
        return MessageKind::File;
    case ffi::MessageKind::Voice:
        return MessageKind::Voice;
    case ffi::MessageKind::Video:
        return MessageKind::Video;
    case ffi::MessageKind::Gif:
        return MessageKind::Gif;
    case ffi::MessageKind::Link:
        return MessageKind::Link;
    case ffi::MessageKind::Notice:
        return MessageKind::Notice;
    case ffi::MessageKind::Contact:
        return MessageKind::Contact;
    case ffi::MessageKind::Location:
        return MessageKind::Location;
    case ffi::MessageKind::Reminder:
        return MessageKind::Reminder;
    case ffi::MessageKind::BankCard:
        return MessageKind::BankCard;
    case ffi::MessageKind::Drawn:
        return MessageKind::Drawn;
    case ffi::MessageKind::Poll:
        return MessageKind::Poll;
    case ffi::MessageKind::Call:
        return MessageKind::Call;
    }
    Q_UNREACHABLE_RETURN(MessageKind::Unsupported);
}

Attachment toQt(const ffi::AttachmentItem &item)
{
    return {.url = toQt(item.url),
            .thumb = toQt(item.thumb),
            .name = toQt(item.name),
            .size = item.size,
            .width = item.width,
            .height = item.height,
            .durationMs = item.duration_ms,
            .album = toQt(item.album),
            .albumPlace = item.album_place};
}

Quote toQt(const ffi::QuoteItem &item)
{
    return {.serverId = toQt(item.server_id),
            .clientId = toQt(item.client_id),
            .kind = toQt(item.kind),
            .senderName = toQt(item.sender_name),
            .text = toQt(item.text)};
}

QList<Style> toQt(const rust::Vec<ffi::StyleItem> &items)
{
    QList<Style> styles;
    for (const ffi::StyleItem &item : items)
        styles.append({.start = item.start, .length = item.length, .look = toQt(item.look)});
    return styles;
}

QList<Reaction> toQt(const rust::Vec<ffi::ReactionItem> &items)
{
    QList<Reaction> reactions;
    for (const ffi::ReactionItem &item : items)
        reactions.append({.icon = toQt(item.icon), .count = item.count, .mine = item.mine});
    return reactions;
}

QList<Mention> toQt(const rust::Vec<ffi::MentionItem> &items)
{
    QList<Mention> mentions;
    for (const ffi::MentionItem &item : items)
        mentions.append({.userId = toQt(item.user_id), .start = item.start, .length = item.length});
    return mentions;
}

AccountRow::Status toQt(ffi::AccountStatus status)
{
    switch (status) {
    case ffi::AccountStatus::Connecting:
        return AccountRow::Connecting;
    case ffi::AccountStatus::Online:
        return AccountRow::Online;
    case ffi::AccountStatus::Offline:
        return AccountRow::Offline;
    case ffi::AccountStatus::Expired:
        return AccountRow::Expired;
    case ffi::AccountStatus::Unavailable:
        return AccountRow::Unavailable;
    }
    Q_UNREACHABLE_RETURN(AccountRow::Unavailable);
}

LoginStatus::Step toQt(ffi::LoginStep step)
{
    switch (step) {
    case ffi::LoginStep::Gone:
        return LoginStatus::Gone;
    case ffi::LoginStep::Requesting:
        return LoginStatus::Requesting;
    case ffi::LoginStep::WaitingScan:
        return LoginStatus::WaitingScan;
    case ffi::LoginStep::WaitingConfirm:
        return LoginStatus::WaitingConfirm;
    case ffi::LoginStep::Authorized:
        return LoginStatus::Authorized;
    case ffi::LoginStep::Expired:
        return LoginStatus::Expired;
    case ffi::LoginStep::Limited:
        return LoginStatus::Limited;
    case ffi::LoginStep::Refused:
        return LoginStatus::Refused;
    case ffi::LoginStep::Letters:
        return LoginStatus::Letters;
    case ffi::LoginStep::Code:
        return LoginStatus::Code;
    case ffi::LoginStep::NewPassword:
        return LoginStatus::NewPassword;
    case ffi::LoginStep::Failed:
        return LoginStatus::Failed;
    }
    Q_UNREACHABLE_RETURN(LoginStatus::Failed);
}

} // namespace

struct CoreClient::Private
{
    std::shared_ptr<UiWaker::Target> wakeTarget;
    std::optional<rust::Box<ffi::Core>> core;
};

CoreClient::CoreClient() : d(std::make_unique<Private>())
{
    d->wakeTarget = std::make_shared<UiWaker::Target>(this, [this] { deliverChanges(); });
}

CoreClient::~CoreClient()
{
    d->wakeTarget->detach();
}

template<typename Start>
std::unique_ptr<CoreClient> CoreClient::create(Start start)
{
    std::unique_ptr<CoreClient> client(new CoreClient);
    try {
        client->d->core.emplace(start(std::make_unique<UiWaker>(client->d->wakeTarget)));
    } catch (const rust::Error &error) {
        qCritical() << "Cannot start the engine:" << error.what();
        return nullptr;
    }
    return client;
}

std::unique_ptr<CoreClient> CoreClient::demo(int conversations, int messages)
{
    return create([=](std::unique_ptr<UiWaker> waker) {
        return ffi::new_demo_core(std::move(waker), quint32(qMax(0, conversations)),
                                  quint32(qMax(0, messages)));
    });
}

std::unique_ptr<CoreClient> CoreClient::open(const QString &dataFolder)
{
    return create([&](std::unique_ptr<UiWaker> waker) {
        return ffi::new_core(std::move(waker), Utf8(dataFolder), Utf8(QStringLiteral(APP_ID)));
    });
}

std::unique_ptr<CoreClient> CoreClient::fake(const QString &dataFolder)
{
    return create([&](std::unique_ptr<UiWaker> waker) {
        return ffi::new_fake_core(std::move(waker), Utf8(dataFolder));
    });
}

QList<AccountRow> CoreClient::accounts() const
{
    QList<AccountRow> rows;
    for (const ffi::AccountItem &item : (*d->core)->accounts()) {
        rows.append({.id = toQt(item.id),
                     .person = toQt(item.person),
                     .name = toQt(item.name),
                     .avatar = toQt(item.avatar),
                     .status = toQt(item.status),
                     .unread = item.unread,
                     .complete = item.complete});
    }
    return rows;
}

bool CoreClient::keysInFile() const
{
    return (*d->core)->keys_in_file();
}

void CoreClient::noteTrouble(const QString &what)
{
    ffi::note_trouble(Utf8(what));
}

quint64 CoreClient::startLogin(const QString &renew)
{
    return (*d->core)->start_login(Utf8(renew));
}

quint64 CoreClient::startPasswordLogin(const QString &phone, const QString &password,
                                       const QString &renew)
{
    return (*d->core)->start_password_login(Utf8(phone), Utf8(password), Utf8(renew));
}

quint64 CoreClient::startPasswordReset(const QString &phone, const QString &renew)
{
    return (*d->core)->start_password_reset(Utf8(phone), Utf8(renew));
}

LoginStatus CoreClient::login(quint64 id) const
{
    const ffi::LoginItem item = (*d->core)->login(id);
    return {.step = toQt(item.step),
            .png = QByteArray(reinterpret_cast<const char *>(item.png.data()), qsizetype(item.png.size())),
            .expiresAt = item.expires_at_ms,
            .name = toQt(item.name),
            .retryAfter = item.retry_after_s,
            .code = item.code,
            .account = toQt(item.account),
            .again = item.again};
}

void CoreClient::answerLogin(quint64 id, const QString &letters)
{
    (*d->core)->answer_login(id, Utf8(letters));
}

void CoreClient::cancelLogin(quint64 id)
{
    (*d->core)->cancel_login(id);
}

quint64 CoreClient::signOut(const QString &account)
{
    return (*d->core)->sign_out(Utf8(account));
}

quint64 CoreClient::reopen(const QString &account)
{
    return (*d->core)->reopen(Utf8(account));
}

quint64 CoreClient::deleteData(const QString &account)
{
    return (*d->core)->delete_data(Utf8(account));
}

QList<ConversationRow> CoreClient::conversations(const QString &account) const
{
    const auto items = (*d->core)->conversations(Utf8(account));
    QList<ConversationRow> rows;
    rows.reserve(qsizetype(items.size()));
    for (const ffi::ConversationItem &item : items) {
        rows.append({.key = toQt(item.key),
                     .title = toQt(item.title),
                     .avatar = toQt(item.avatar),
                     .preview = toQt(item.preview),
                     .previewOutgoing = item.preview_outgoing,
                     .previewSender = toQt(item.preview_sender),
                     .previewRecalled = item.preview_recalled,
                     .previewKind = toQt(item.preview_kind),
                     .timestamp = item.last_ts_ms,
                     .unread = item.unread,
                     .marked = item.marked,
                     .aside = item.aside,
                     .pinned = item.pinned,
                     .mutedUntil = item.muted_until_ms,
                     .label = item.label,
                     .hidden = item.hidden,
                     .lifetime = item.lifetime_ms});
    }
    return rows;
}

QList<LabelRow> CoreClient::labels(const QString &account) const
{
    QList<LabelRow> rows;
    for (const ffi::LabelItem &item : (*d->core)->labels(Utf8(account)))
        rows.append({.id = item.id, .name = toQt(item.name), .color = toQt(item.color)});
    return rows;
}

QList<ContactRow> CoreClient::contacts(const QString &account) const
{
    QList<ContactRow> rows;
    for (const ffi::ContactItem &item : (*d->core)->contacts(Utf8(account)))
        rows.append({.key = toQt(item.key), .name = toQt(item.name), .avatar = toQt(item.avatar)});
    return rows;
}

static QStringList toQt(const rust::Vec<rust::String> &texts)
{
    QStringList list;
    list.reserve(qsizetype(texts.size()));
    for (const rust::String &text : texts)
        list.append(toQt(text));
    return list;
}

static QList<MessageRow> toRows(const rust::Vec<ffi::MessageItem> &items)
{
    QList<MessageRow> rows;
    rows.reserve(qsizetype(items.size()));
    for (const ffi::MessageItem &item : items) {
        rows.append({.localId = item.local_id,
                     .senderId = toQt(item.sender_id),
                     .senderName = toQt(item.sender_name),
                     .senderAvatar = toQt(item.sender_avatar),
                     .body = toQt(item.body),
                     .timestamp = item.ts_ms,
                     .outgoing = item.outgoing,
                     .kind = toQt(item.kind),
                     .state = toQt(item.state),
                     .recalled = item.recalled || item.removed,
                     .removed = item.removed,
                     .passing = item.passing,
                     .onServer = item.on_server,
                     .answerable = item.answerable,
                     .reached = item.reached == ffi::Reached::Eyes     ? MessageRow::Eyes
                                : item.reached == ffi::Reached::Device ? MessageRow::Device
                                                                       : MessageRow::Server,
                     .seenBy = toQt(item.seen_by),
                     .mentions = toQt(item.mentions),
                     .styles = toQt(item.styles),
                     .attachment = toQt(item.attachment),
                     .quote = toQt(item.quote),
                     .reactions = toQt(item.reactions)});
    }
    return rows;
}

QList<MessageRow> CoreClient::messageWindow(const QString &account, const QString &conversationKey) const
{
    return toRows((*d->core)->message_window(Utf8(account), Utf8(conversationKey)));
}

quint64 CoreClient::loadShared(const QString &account, const QString &conversationKey, Shared what, int limit)
{
    return (*d->core)->load_shared(Utf8(account), Utf8(conversationKey), ffi::Shared(quint8(what)), size_t(limit));
}

QList<MessageRow> CoreClient::takeShared(quint64 request)
{
    return toRows((*d->core)->take_shared(request));
}

quint64 CoreClient::openConversation(const QString &account, const QString &conversationKey)
{
    return (*d->core)->open_conversation(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::openAt(const QString &account, const QString &conversationKey, qint64 localId)
{
    return (*d->core)->open_at(Utf8(account), Utf8(conversationKey), localId);
}

quint64 CoreClient::search(const QString &account, const QString &words, const QString &within)
{
    return (*d->core)->search(Utf8(account), Utf8(words), Utf8(within));
}

QList<HitRow> CoreClient::takeHits(quint64 request)
{
    QList<HitRow> rows;
    for (const ffi::HitItem &item : (*d->core)->take_hits(request))
        rows.append({.conversationKey = toQt(item.conversation),
                     .localId = item.local_id,
                     .senderName = toQt(item.sender_name),
                     .outgoing = item.outgoing,
                     .kind = toQt(item.kind),
                     .body = toQt(item.body),
                     .timestamp = item.ts_ms});
    return rows;
}

quint64 CoreClient::measurePictures(const QString &account)
{
    return (*d->core)->measure_pictures(Utf8(account));
}

quint64 CoreClient::takeSize(quint64 request)
{
    return (*d->core)->take_size(request);
}

quint64 CoreClient::clearPictures(const QString &account)
{
    return (*d->core)->clear_pictures(Utf8(account));
}

quint64 CoreClient::loadOlder(const QString &account, const QString &conversationKey)
{
    return (*d->core)->load_older(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::loadNewer(const QString &account, const QString &conversationKey)
{
    return (*d->core)->load_newer(Utf8(account), Utf8(conversationKey));
}

static rust::Vec<ffi::MentionItem> listOf(const QList<Mention> &mentions)
{
    rust::Vec<ffi::MentionItem> list;
    for (const Mention &mention : mentions)
        list.push_back({.user_id = mention.userId.toStdString(), .start = mention.start, .length = mention.length});
    return list;
}

quint64 CoreClient::sendText(const QString &account, const QString &conversationKey,
                             const QString &text, qint64 replyTo, const QList<Mention> &mentions,
                             const QList<Style> &styles, qint64 due)
{
    rust::Vec<ffi::StyleItem> looks;
    for (const Style &style : styles)
        looks.push_back({.start = style.start, .length = style.length, .look = style.look.toStdString()});
    return (*d->core)->send_text(Utf8(account), Utf8(conversationKey), Utf8(text), replyTo, listOf(mentions), std::move(looks), due);
}

quint64 CoreClient::previewLink(const QString &account, const QString &link)
{
    return (*d->core)->preview_link(Utf8(account), Utf8(link));
}

LinkPage CoreClient::takeLink(quint64 request)
{
    const ffi::LinkItem page = (*d->core)->take_link(request);
    return {.url = toQt(page.url), .title = toQt(page.title), .description = toQt(page.description), .site = toQt(page.site), .picture = toQt(page.picture)};
}

quint64 CoreClient::sendLink(const QString &account, const QString &conversationKey, const QString &text,
                             const QList<Mention> &mentions, const LinkPage &page)
{
    return (*d->core)->send_link(Utf8(account), Utf8(conversationKey), Utf8(text), listOf(mentions),
                                 {.url = page.url.toStdString(), .title = page.title.toStdString(), .description = page.description.toStdString(),
                                  .site = page.site.toStdString(), .picture = page.picture.toStdString()});
}

quint64 CoreClient::sendFiles(const QString &account, const QString &conversationKey,
                              const QStringList &paths, const QString &words)
{
    rust::Vec<rust::String> list;
    for (const QString &path : paths)
        list.push_back(rust::String(reinterpret_cast<const char16_t *>(path.utf16()), size_t(path.size())));
    return (*d->core)->send_files(Utf8(account), Utf8(conversationKey), std::move(list), Utf8(words));
}

double CoreClient::sendingProgress(const QString &account, qint64 localId) const
{
    const ffi::TransferItem item = (*d->core)->sending_progress(Utf8(account), localId);
    return item.all > 0 ? qMin(1.0, double(item.done) / double(item.all)) : -1;
}

void CoreClient::cancelSending(const QString &account, qint64 localId)
{
    (*d->core)->cancel_sending(Utf8(account), localId);
}

quint64 CoreClient::sendSticker(const QString &account, const QString &conversationKey, const StickerRef &sticker)
{
    return (*d->core)->send_sticker(Utf8(account), Utf8(conversationKey), sticker.id, sticker.category, sticker.style);
}

quint64 CoreClient::loadStickerPacks(const QString &account)
{
    return (*d->core)->load_sticker_packs(Utf8(account));
}

QList<StickerPack> CoreClient::takeStickerPacks(quint64 request)
{
    QList<StickerPack> packs;
    for (const ffi::StickerPackItem &item : (*d->core)->take_sticker_packs(request))
        packs.append({.id = item.id, .name = toQt(item.name), .icon = toQt(item.icon)});
    return packs;
}

quint64 CoreClient::loadRecentStickers(const QString &account)
{
    return (*d->core)->load_stickers(Utf8(account), ffi::StickerSource::Recent, 0, rust::Str());
}

quint64 CoreClient::loadStickers(const QString &account, quint32 pack)
{
    return (*d->core)->load_stickers(Utf8(account), ffi::StickerSource::Pack, pack, rust::Str());
}

quint64 CoreClient::searchStickers(const QString &account, const QString &words)
{
    return (*d->core)->load_stickers(Utf8(account), ffi::StickerSource::Words, 0, Utf8(words));
}

quint64 CoreClient::suggestStickers(const QString &account, const QString &words)
{
    return (*d->core)->load_stickers(Utf8(account), ffi::StickerSource::Fitting, 0, Utf8(words));
}

QList<StickerRef> CoreClient::takeStickers(quint64 request)
{
    QList<StickerRef> stickers;
    for (const ffi::StickerItem &item : (*d->core)->take_stickers(request))
        stickers.append({.id = item.id, .category = item.category, .style = item.style, .url = toQt(item.url)});
    return stickers;
}

quint64 CoreClient::translate(const QString &account, qint64 localId, const QString &part, const QString &into)
{
    return (*d->core)->translate(Utf8(account), localId, Utf8(part), Utf8(into));
}

QString CoreClient::takeTranslation(quint64 request)
{
    return toQt((*d->core)->take_translation(request));
}

quint64 CoreClient::loadGifs(const QString &account, const QString &words, quint32 from)
{
    return (*d->core)->load_gifs(Utf8(account), Utf8(words), from);
}

GifPage CoreClient::takeGifs(quint64 request)
{
    const ffi::GifPage found = (*d->core)->take_gifs(request);
    GifPage page{.more = found.more};
    for (const ffi::GifItem &gif : found.gifs)
        page.gifs.append({.url = toQt(gif.url), .preview = toQt(gif.preview), .width = gif.width, .height = gif.height});
    return page;
}

quint64 CoreClient::loadGifTopics(const QString &account)
{
    return (*d->core)->load_gif_topics(Utf8(account));
}

QList<GifTopic> CoreClient::takeGifTopics(quint64 request)
{
    QList<GifTopic> topics;
    for (const ffi::GifTopicItem &topic : (*d->core)->take_gif_topics(request))
        topics.append({.name = toQt(topic.name), .english = toQt(topic.english), .words = toQt(topic.words)});
    return topics;
}

quint64 CoreClient::sendGif(const QString &account, const QString &conversationKey, const GifRef &gif)
{
    return (*d->core)->send_gif(Utf8(account), Utf8(conversationKey),
                                {.url = gif.url.toStdString(), .preview = gif.preview.toStdString(), .width = gif.width, .height = gif.height});
}

quint64 CoreClient::react(const QString &account, qint64 localId, const QString &icon)
{
    return (*d->core)->react(Utf8(account), localId, Utf8(icon));
}

static rust::Vec<int64_t> toRust(const QList<qint64> &ids)
{
    rust::Vec<int64_t> list;
    for (const qint64 id : ids)
        list.push_back(id);
    return list;
}

quint64 CoreClient::recall(const QString &account, const QList<qint64> &localIds)
{
    return (*d->core)->recall(Utf8(account), toRust(localIds));
}

quint64 CoreClient::bringBack(const QString &account, const QList<qint64> &localIds)
{
    return (*d->core)->bring_back(Utf8(account), toRust(localIds));
}

quint64 CoreClient::hide(const QString &account, const QList<qint64> &localIds)
{
    return (*d->core)->hide(Utf8(account), toRust(localIds));
}

quint64 CoreClient::retrySend(const QString &account, qint64 localId)
{
    return (*d->core)->retry_send(Utf8(account), localId);
}

quint64 CoreClient::markRead(const QString &account, const QString &conversationKey, bool tell)
{
    return (*d->core)->mark_read(Utf8(account), Utf8(conversationKey), tell);
}

void CoreClient::limitLog(int days, int megabytes)
{
    (*d->core)->limit_log(quint32(qMax(1, days)), quint32(qMax(1, megabytes)));
}

bool CoreClient::hasTwoBoxes(const QString &account) const
{
    return (*d->core)->has_two_boxes(Utf8(account));
}

quint64 CoreClient::setTwoBoxes(const QString &account, bool on)
{
    return (*d->core)->set_two_boxes(Utf8(account), on);
}

quint64 CoreClient::setAside(const QString &account, const QString &conversationKey, bool aside)
{
    return (*d->core)->set_aside(Utf8(account), Utf8(conversationKey), aside);
}

quint64 CoreClient::setMarked(const QString &account, const QString &conversationKey, bool marked)
{
    return (*d->core)->set_marked(Utf8(account), Utf8(conversationKey), marked);
}

quint64 CoreClient::setHidden(const QString &account, const QString &conversationKey, bool hidden)
{
    return (*d->core)->set_hidden(Utf8(account), Utf8(conversationKey), hidden);
}

quint64 CoreClient::setHiddenPin(const QString &account, const QString &old, const QString &fresh)
{
    return (*d->core)->set_hidden_pin(Utf8(account), Utf8(old), Utf8(fresh));
}

bool CoreClient::hasHiddenPin(const QString &account) const
{
    return (*d->core)->has_hidden_pin(Utf8(account));
}

bool CoreClient::opensHidden(const QString &account, const QString &digits) const
{
    return (*d->core)->opens_hidden(Utf8(account), Utf8(digits));
}

quint64 CoreClient::setLifetime(const QString &account, const QString &conversationKey, qint64 lifetime)
{
    return (*d->core)->set_lifetime(Utf8(account), Utf8(conversationKey), lifetime);
}

quint64 CoreClient::clearConversation(const QString &account, const QString &conversationKey)
{
    return (*d->core)->clear_conversation(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::saveLabel(const QString &account, qint64 id, const QString &name, const QString &color)
{
    return (*d->core)->save_label(Utf8(account), id, Utf8(name), Utf8(color));
}

quint64 CoreClient::removeLabel(const QString &account, qint64 id)
{
    return (*d->core)->remove_label(Utf8(account), id);
}

quint64 CoreClient::setPinned(const QString &account, const QString &conversationKey, bool pinned)
{
    return (*d->core)->set_pinned(Utf8(account), Utf8(conversationKey), pinned);
}

quint64 CoreClient::mute(const QString &account, const QString &conversationKey, qint64 seconds)
{
    return (*d->core)->mute(Utf8(account), Utf8(conversationKey), seconds);
}

quint64 CoreClient::setLabel(const QString &account, const QString &conversationKey, qint64 label)
{
    return (*d->core)->set_label(Utf8(account), Utf8(conversationKey), label);
}

quint64 CoreClient::tellTyping(const QString &account, const QString &conversationKey)
{
    return (*d->core)->tell_typing(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::playVoice(const QString &account, const QString &url)
{
    return (*d->core)->play_voice(Utf8(account), Utf8(url));
}

QByteArray CoreClient::takePeaks(quint64 request)
{
    const auto peaks = (*d->core)->take_peaks(request);
    return QByteArray(reinterpret_cast<const char *>(peaks.data()), qsizetype(peaks.size()));
}

VoiceState CoreClient::voiceState() const
{
    const ffi::VoiceItem item = (*d->core)->voice_state();
    return {.url = toQt(item.url), .playing = item.playing, .position = item.position_ms, .duration = item.duration_ms};
}

void CoreClient::pauseVoice()
{
    (*d->core)->pause_voice();
}

void CoreClient::seekVoice(quint32 position)
{
    (*d->core)->seek_voice(position);
}

void CoreClient::stopVoice()
{
    (*d->core)->stop_voice();
}

static Person personFrom(const ffi::PersonItem &item)
{
    Person person{.id = toQt(item.id), .name = toQt(item.name), .ownName = toQt(item.own_name), .avatar = toQt(item.avatar),
                  .largeAvatar = toQt(item.large_avatar), .about = toQt(item.about), .birthday = toQt(item.birthday), .gender = Person::Gender(quint8(item.gender)),
                  .cover = toQt(item.cover), .phone = toQt(item.phone), .groups = {}, .isFriend = item.is_friend,
                  .isBlocked = item.is_blocked, .isOfficial = item.is_official, .words = toQt(item.words), .received = item.received,
            .suggestion = toQt(item.suggestion)};
    for (const rust::String &group : item.groups)
        person.groups.append(toQt(group));
    return person;
}

quint64 CoreClient::findPerson(const QString &account, const QString &phone)
{
    return (*d->core)->find_person(Utf8(account), Utf8(phone));
}

quint64 CoreClient::loadPerson(const QString &account, const QString &id)
{
    return (*d->core)->load_person(Utf8(account), Utf8(id));
}

quint64 CoreClient::startCall(const QString &account, const QString &person, bool shows)
{
    return (*d->core)->start_call(Utf8(account), Utf8(person), shows);
}

static CallRow toRow(const ffi::CallItem &item)
{
    QList<CallPartner> others;
    for (const ffi::CallPartnerItem &partner : item.others)
        others.append({.id = partner.id,
                       .person = toQt(partner.person),
                       .silent = partner.silent,
                       .sight = partner.width ? QSize(int(partner.width), int(partner.height)) : QSize()});
    return {.number = item.number,
            .account = toQt(item.account),
            .person = toQt(item.person),
            .inGroup = item.in_group,
            .group = toQt(item.group),
            .others = others,
            .couldNotAdd = item.could_not_add,
            .incoming = item.incoming,
            .video = item.video,
            .sight = item.width ? QSize(int(item.width), int(item.height)) : QSize(),
            .showing = int(item.showing),
            .showsScreen = item.shows_screen,
            .ownSight = item.own_width ? QSize(int(item.own_width), int(item.own_height)) : QSize(),
            .tapeSeconds = item.tape_s,
            .tapeFile = toQt(item.tape_file),
            .tapeFailed = item.tape_failed,
            .step = int(item.step),
            .talked = item.talked_ms,
            .muted = item.muted,
            .held = item.held,
            .deaf = item.deaf,
            .silentThere = item.silent_there,
            .weak = item.weak,
            .level = item.level};
}

CallRow CoreClient::call() const
{
    return toRow((*d->core)->call_state());
}

QList<CallRow> CoreClient::ringingCalls() const
{
    QList<CallRow> rows;
    for (const ffi::CallItem &item : (*d->core)->ringing_calls())
        rows.append(toRow(item));
    return rows;
}

void CoreClient::pickCall(quint64 number)
{
    (*d->core)->pick_call(number);
}

void CoreClient::declineCall(quint64 number)
{
    (*d->core)->decline_call(number);
}

void CoreClient::acceptCall()
{
    (*d->core)->accept_call();
}

void CoreClient::hangUpCall()
{
    (*d->core)->hang_up_call();
}

void CoreClient::muteCall(bool muted)
{
    (*d->core)->mute_call(muted);
}

void CoreClient::holdCall(bool held)
{
    (*d->core)->hold_call(held);
}

void CoreClient::dismissCall()
{
    (*d->core)->dismiss_call();
}

quint64 CoreClient::loadQuickMessages(const QString &account)
{
    return (*d->core)->load_quick_messages(Utf8(account));
}

quint64 CoreClient::saveQuickMessage(const QString &account, const QuickMessage &message)
{
    return (*d->core)->save_quick_message(Utf8(account), message.id, Utf8(message.keyword), Utf8(message.text));
}

quint64 CoreClient::removeQuickMessage(const QString &account, qint64 id)
{
    return (*d->core)->remove_quick_message(Utf8(account), id);
}

QList<QuickMessage> CoreClient::takeQuickMessages(quint64 request)
{
    QList<QuickMessage> messages;
    for (const ffi::QuickItem &item : (*d->core)->take_quick_messages(request))
        messages.append({.id = item.id, .keyword = toQt(item.keyword), .text = toQt(item.text)});
    return messages;
}

quint64 CoreClient::loadProfile(const QString &account, const QString &id)
{
    return (*d->core)->load_profile(Utf8(account), Utf8(id));
}

quint64 CoreClient::loadMe(const QString &account)
{
    return (*d->core)->load_me(Utf8(account));
}

quint64 CoreClient::changeWhoIAm(const QString &account, const QString &name, const QString &birthday, Person::Gender gender)
{
    return (*d->core)->change_who_i_am(Utf8(account), Utf8(name), Utf8(birthday),
                                       gender == Person::Male     ? ffi::Gender::Male
                                       : gender == Person::Female ? ffi::Gender::Female
                                                                  : ffi::Gender::Unknown);
}

quint64 CoreClient::changeAboutMe(const QString &account, const QString &words)
{
    return (*d->core)->change_about_me(Utf8(account), Utf8(words));
}

quint64 CoreClient::changeMyPicture(const QString &account, const QByteArray &jpeg, int side)
{
    const rust::Slice<const uint8_t> bytes(reinterpret_cast<const uint8_t *>(jpeg.constData()), size_t(jpeg.size()));
    return (*d->core)->change_my_picture(Utf8(account), bytes, uint32_t(side));
}

quint64 CoreClient::useMyPicture(const QString &account, const QString &id)
{
    return (*d->core)->use_my_picture(Utf8(account), Utf8(id));
}

quint64 CoreClient::forgetMyPicture(const QString &account, const QString &id)
{
    return (*d->core)->forget_my_picture(Utf8(account), Utf8(id));
}

quint64 CoreClient::loadMyPictures(const QString &account)
{
    return (*d->core)->load_my_pictures(Utf8(account));
}

QList<QPair<QString, QString>> CoreClient::takeMyPictures(quint64 request)
{
    QList<QPair<QString, QString>> pictures;
    for (const ffi::OwnPictureItem &item : (*d->core)->take_my_pictures(request))
        pictures.append({toQt(item.id), toQt(item.url)});
    return pictures;
}

Person CoreClient::takePerson(quint64 request)
{
    return personFrom((*d->core)->take_person(request));
}

quint64 CoreClient::loadBlocked(const QString &account)
{
    return (*d->core)->load_blocked(Utf8(account));
}

quint64 CoreClient::loadPresence(const QString &account)
{
    return (*d->core)->load_presence(Utf8(account));
}

QHash<QString, qint64> CoreClient::takePresence(quint64 request)
{
    QHash<QString, qint64> seen;
    for (const ffi::PresenceItem &item : (*d->core)->take_presence(request))
        seen.insert(toQt(item.id), item.seen_ms);
    return seen;
}

quint64 CoreClient::loadInvitations(const QString &account)
{
    return (*d->core)->load_invitations(Utf8(account));
}

QList<Invitation> CoreClient::takeInvitations(quint64 request)
{
    QList<Invitation> list;
    for (const ffi::InvitationItem &one : (*d->core)->take_invitations(request))
        list.append({.group = toQt(one.group), .name = toQt(one.name), .avatar = toQt(one.avatar), .by = toQt(one.by), .waits = one.waits});
    return list;
}

quint64 CoreClient::answerInvitation(const QString &account, const QString &group, bool yes)
{
    return (*d->core)->answer_invitation(Utf8(account), Utf8(group), yes);
}

quint64 CoreClient::loadFriendRequests(const QString &account)
{
    return (*d->core)->load_friend_requests(Utf8(account));
}

QList<Person> CoreClient::takeFriendRequests(quint64 request)
{
    QList<Person> people;
    for (const ffi::PersonItem &item : (*d->core)->take_friend_requests(request))
        people.append(personFrom(item));
    return people;
}

quint64 CoreClient::befriend(const QString &account, const QString &id, FriendDeed deed, const QString &words)
{
    return (*d->core)->befriend(Utf8(account), Utf8(id), ffi::FriendDeed(quint8(deed)), Utf8(words));
}

static rust::Vec<rust::String> toRust(const QStringList &list)
{
    rust::Vec<rust::String> items;
    for (const QString &item : list)
        items.push_back(rust::String(item.toStdString()));
    return items;
}

quint64 CoreClient::loadGroup(const QString &account, const QString &group)
{
    return (*d->core)->load_group(Utf8(account), Utf8(group));
}

quint64 CoreClient::lookAtLink(const QString &account, const QString &link)
{
    return (*d->core)->look_at_link(Utf8(account), Utf8(link));
}

Group CoreClient::takeGroup(quint64 request)
{
    const ffi::GroupItem item = (*d->core)->take_group(request);
    const auto members = [](const rust::Vec<ffi::MemberItem> &items) {
        QList<GroupMember> list;
        for (const ffi::MemberItem &one : items)
            list.append({toQt(one.id), toQt(one.name), toQt(one.avatar), int(one.role)});
        return list;
    };
    Group group{.id = toQt(item.id), .name = toQt(item.name), .avatar = toQt(item.avatar), .about = toQt(item.about),
                .members = members(item.members), .total = int(item.total), .role = int(item.role), .settings = {},
                .link = toQt(item.link), .waiting = members(item.waiting), .blocked = members(item.blocked)};
    for (const bool on : item.settings)
        group.settings.append(on);
    return group;
}

quint64 CoreClient::actInGroup(const QString &account, const QString &group, GroupDeed deed, const QStringList &people,
                               const QString &words)
{
    return (*d->core)->group_act(Utf8(account), Utf8(group), ffi::GroupDeed(quint8(deed)), toRust(people), Utf8(words));
}

quint64 CoreClient::setGroupSetting(const QString &account, const QString &group, int setting, bool on)
{
    return (*d->core)->set_group_setting(Utf8(account), Utf8(group), size_t(setting), on);
}

quint64 CoreClient::setGroupPicture(const QString &account, const QString &group, const QByteArray &jpeg)
{
    const rust::Slice<const uint8_t> bytes(reinterpret_cast<const uint8_t *>(jpeg.constData()), size_t(jpeg.size()));
    return (*d->core)->set_group_picture(Utf8(account), Utf8(group), bytes);
}

quint64 CoreClient::startGroupCall(const QString &account, const QString &group, const QStringList &people, bool shows)
{
    return (*d->core)->start_group_call(Utf8(account), Utf8(group), toRust(people), shows);
}

static ffi::PictureItem toItem(const QImage &image)
{
    const QImage plain = image.convertToFormat(QImage::Format_RGBA8888);
    ffi::PictureItem item{uint32_t(plain.width()), uint32_t(plain.height()), {}};
    item.pixels.reserve(size_t(plain.width()) * size_t(plain.height()) * 4);
    for (int y = 0; y < plain.height(); ++y) {
        for (const uchar *at = plain.constScanLine(y), *end = at + qsizetype(plain.width()) * 4; at != end; ++at)
            item.pixels.push_back(*at);
    }
    return item;
}

void CoreClient::dressPartner(quint32 partner, const QImage &card, const QImage &label)
{
    (*d->core)->dress_partner(partner, toItem(card), toItem(label));
}

void CoreClient::addToCall(const QStringList &people)
{
    (*d->core)->add_to_call(toRust(people));
}

quint64 CoreClient::createGroup(const QString &account, const QString &name, const QStringList &people)
{
    return (*d->core)->create_group(Utf8(account), Utf8(name), toRust(people));
}

QString CoreClient::takeCreated(quint64 request)
{
    return toQt((*d->core)->take_created(request));
}

quint64 CoreClient::joinGroup(const QString &account, const QString &link)
{
    return (*d->core)->join_group(Utf8(account), Utf8(link));
}

quint64 CoreClient::forward(const QString &account, const QList<qint64> &localIds, const QStringList &conversationKeys)
{
    return (*d->core)->forward(Utf8(account), toRust(localIds), toRust(conversationKeys));
}

quint64 CoreClient::sendContact(const QString &account, const QString &conversationKey, const QString &person)
{
    return (*d->core)->send_contact(Utf8(account), Utf8(conversationKey), Utf8(person));
}

quint64 CoreClient::openFilm(const QString &account, const QString &url, bool silent)
{
    return (*d->core)->open_film(Utf8(account), Utf8(url), silent);
}

bool CoreClient::showFilm(quint64 film)
{
    return (*d->core)->show_film(film);
}

FilmState CoreClient::filmState(quint64 film) const
{
    const ffi::FilmItem item = (*d->core)->film_state(film);
    return {.playing = item.playing, .waiting = item.waiting, .position = item.position_ms, .duration = item.duration_ms,
            .size = QSize(int(item.width), int(item.height)), .turns = item.turns};
}

void CoreClient::playFilm(quint64 film)
{
    (*d->core)->play_film(film);
}

void CoreClient::pauseFilm(quint64 film)
{
    (*d->core)->pause_film(film);
}

void CoreClient::seekFilm(quint64 film, quint32 position)
{
    (*d->core)->seek_film(film, position);
}

void CoreClient::setFilmSpeed(quint64 film, double speed)
{
    (*d->core)->set_film_speed(film, speed);
}

void CoreClient::silenceFilm(quint64 film, bool silent)
{
    (*d->core)->silence_film(film, silent);
}

void CoreClient::closeFilm(quint64 film)
{
    (*d->core)->close_film(film);
}

quint64 CoreClient::hasPasscode()
{
    return (*d->core)->has_passcode();
}

quint64 CoreClient::checkPasscode(const QString &code)
{
    return (*d->core)->check_passcode(Utf8(code));
}

int CoreClient::passcodeWait() const
{
    return int((*d->core)->passcode_wait());
}

quint64 CoreClient::changePasscode(const QString &old, const QString &fresh)
{
    return (*d->core)->change_passcode(Utf8(old), Utf8(fresh));
}

quint64 CoreClient::forgetPasscode()
{
    return (*d->core)->forget_passcode();
}

quint64 CoreClient::startRecording()
{
    return (*d->core)->start_recording();
}

RecorderState CoreClient::recordingState() const
{
    const ffi::RecorderItem item = (*d->core)->recording_state();
    return {.recording = item.recording, .duration = item.duration_ms, .level = item.level, .full = item.full};
}

void CoreClient::cancelRecording()
{
    (*d->core)->cancel_recording();
}

quint64 CoreClient::sendRecording(const QString &account, const QString &conversationKey)
{
    return (*d->core)->send_recording(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::readVoice(const QString &account, qint64 localId)
{
    return (*d->core)->read_voice(Utf8(account), localId);
}

quint64 CoreClient::lookForUpdate(const QString &current)
{
    return (*d->core)->look_for_update(Utf8(current));
}

NewVersion CoreClient::takeRelease(quint64 request)
{
    const ffi::ReleaseItem item = (*d->core)->take_release(request);
    return {.version = toQt(item.version), .page = toQt(item.page)};
}

quint64 CoreClient::fetchUpdate(const QString &ending, const QString &folder)
{
    return (*d->core)->fetch_update(Utf8(ending), Utf8(folder));
}

quint64 CoreClient::bringHistory(const QString &account, qint64 from)
{
    return (*d->core)->bring_history(Utf8(account), from);
}

HistoryState CoreClient::historyState(const QString &account) const
{
    const ffi::HistoryItem item = (*d->core)->history_step(Utf8(account));
    return {.step = HistoryState::Step(quint8(item.step)), .done = int(item.done), .all = int(item.all), .messages = int(item.messages)};
}

void CoreClient::cancelHistory(const QString &account)
{
    (*d->core)->cancel_history(Utf8(account));
}

quint64 CoreClient::encrypt(const QString &account, const QString &conversationKey)
{
    return (*d->core)->encrypt(Utf8(account), Utf8(conversationKey));
}

bool CoreClient::isDoubted(const QString &account, const QString &conversationKey) const
{
    return (*d->core)->is_doubted(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::trust(const QString &account, const QString &conversationKey)
{
    return (*d->core)->trust(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::loadSafetyCode(const QString &account, const QString &conversationKey)
{
    return (*d->core)->load_safety_code(Utf8(account), Utf8(conversationKey));
}

QString CoreClient::takeSafetyCode(quint64 request)
{
    return toQt((*d->core)->take_safety_code(request));
}

bool CoreClient::isEncrypted(const QString &account, const QString &conversationKey) const
{
    return (*d->core)->is_encrypted(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::backUpForPhone(const QString &account)
{
    return (*d->core)->back_up_for_phone(Utf8(account));
}

quint64 CoreClient::offerHistory(const QString &account, const QString &code)
{
    return (*d->core)->offer_history(Utf8(account), Utf8(code));
}

quint64 CoreClient::fetchHistory(const QString &account, const QString &code, const QString &address)
{
    return (*d->core)->fetch_history(Utf8(account), Utf8(code), Utf8(address));
}

QString CoreClient::newMovingCode()
{
    return toQt(ffi::new_moving_code());
}

QString CoreClient::ownAddress()
{
    return toQt(ffi::own_address());
}

quint64 CoreClient::backUp(const QString &account, const QString &path, const QString &password)
{
    return (*d->core)->back_up(Utf8(account), Utf8(path), Utf8(password));
}

quint64 CoreClient::takeIn(const QString &account, const QString &path, const QString &password)
{
    return (*d->core)->take_in(Utf8(account), Utf8(path), Utf8(password));
}

static PollState pollFrom(const ffi::PollItem &item)
{
    PollState poll{.id = item.id, .question = toQt(item.question), .options = {}, .voters = int(item.voters),
                   .rules = {.several = item.rules.several, .extendable = item.rules.extendable, .anonymous = item.rules.anonymous,
                             .hidden = item.rules.hidden, .closes = item.rules.closes_ms},
                   .closed = item.closed, .ours = item.ours, .created = item.created_ms};
    for (const ffi::PollOptionItem &one : item.options) {
        PollOption option{.id = one.id, .text = toQt(one.text), .votes = int(one.votes), .ours = one.ours, .voters = {}};
        for (const rust::String &voter : one.voters)
            option.voters.append(toQt(voter));
        poll.options.append(option);
    }
    return poll;
}

quint64 CoreClient::loadBoard(const QString &account, const QString &group)
{
    return (*d->core)->load_board(Utf8(account), Utf8(group));
}

QList<BoardEntry> CoreClient::takeBoard(quint64 request)
{
    QList<BoardEntry> entries;
    for (const ffi::BoardEntry &item : (*d->core)->take_board(request))
        entries.append({.poll = pollFrom(item.poll), .note = toQt(item.note), .text = toQt(item.text), .creator = toQt(item.creator),
                        .ours = item.ours, .created = item.created_ms});
    return entries;
}

quint64 CoreClient::loadPoll(const QString &account, qint64 poll)
{
    return (*d->core)->load_poll(Utf8(account), poll);
}

PollState CoreClient::takePoll(quint64 request)
{
    return pollFrom((*d->core)->take_poll(request));
}

quint64 CoreClient::createPoll(const QString &account, const QString &group, const QString &question, const QStringList &options,
                               const PollRules &rules)
{
    return (*d->core)->create_poll(Utf8(account), Utf8(group), Utf8(question), toRust(options),
                                   {.several = rules.several, .extendable = rules.extendable, .anonymous = rules.anonymous,
                                    .hidden = rules.hidden, .closes_ms = rules.closes});
}

quint64 CoreClient::vote(const QString &account, const QString &group, qint64 poll, const QList<qint64> &options)
{
    return (*d->core)->vote(Utf8(account), Utf8(group), poll, toRust(options));
}

quint64 CoreClient::addPollOption(const QString &account, const QString &group, qint64 poll, const QString &text,
                                  const QList<qint64> &chosen)
{
    return (*d->core)->add_poll_option(Utf8(account), Utf8(group), poll, Utf8(text), toRust(chosen));
}

quint64 CoreClient::closePoll(const QString &account, const QString &group, qint64 poll)
{
    return (*d->core)->close_poll(Utf8(account), Utf8(group), poll);
}

quint64 CoreClient::sharePoll(const QString &account, const QString &group, qint64 poll)
{
    return (*d->core)->share_poll(Utf8(account), Utf8(group), poll);
}

quint64 CoreClient::saveNote(const QString &account, const QString &group, const QString &note, const QString &text)
{
    return (*d->core)->save_note(Utf8(account), Utf8(group), Utf8(note), Utf8(text));
}

quint64 CoreClient::removeNote(const QString &account, const QString &group, const QString &note)
{
    return (*d->core)->remove_note(Utf8(account), Utf8(group), Utf8(note));
}

quint64 CoreClient::loadReminders(const QString &account, const QString &conversationKey)
{
    return (*d->core)->load_reminders(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::createReminder(const QString &account, const QString &conversationKey, const QString &title, qint64 start, int repeat)
{
    return (*d->core)->create_reminder(Utf8(account), Utf8(conversationKey), Utf8(title), start, quint8(repeat));
}

quint64 CoreClient::changeReminder(const QString &account, const QString &conversationKey, const QString &id, const QString &title, qint64 start, int repeat)
{
    return (*d->core)->change_reminder(Utf8(account), Utf8(conversationKey), Utf8(id), Utf8(title), start, quint8(repeat));
}

quint64 CoreClient::answerReminder(const QString &account, const QString &conversationKey, const QString &id, bool comes)
{
    return (*d->core)->answer_reminder(Utf8(account), Utf8(conversationKey), Utf8(id), comes);
}

quint64 CoreClient::removeReminder(const QString &account, const QString &conversationKey, const QString &id)
{
    return (*d->core)->remove_reminder(Utf8(account), Utf8(conversationKey), Utf8(id));
}

QList<ReminderRow> CoreClient::takeReminders(quint64 request)
{
    QList<ReminderRow> rows;
    for (const ffi::ReminderItem &item : (*d->core)->take_reminders(request))
        rows.append({.id = toQt(item.id), .title = toQt(item.title), .start = item.start_ms, .repeat = item.repeat, .ours = item.ours,
                     .yes = int(item.yes), .no = int(item.no), .answer = item.answer});
    return rows;
}

quint64 CoreClient::loadReminderAnswers(const QString &account, const QString &id)
{
    return (*d->core)->load_reminder_answers(Utf8(account), Utf8(id));
}

QPair<QStringList, QStringList> CoreClient::takeReminderAnswers(quint64 request)
{
    const ffi::ReminderAnswers said = (*d->core)->take_reminder_answers(request);
    const auto ids = [](const rust::Vec<rust::String> &from) {
        QStringList ids;
        for (const rust::String &id : from)
            ids.append(toQt(id));
        return ids;
    };
    return {ids(said.yes), ids(said.no)};
}

quint64 CoreClient::loadWords(const QString &account, const QString &url)
{
    return (*d->core)->load_words(Utf8(account), Utf8(url));
}

QList<PictureWord> CoreClient::takeWords(quint64 request)
{
    QList<PictureWord> words;
    for (const ffi::WordItem &item : (*d->core)->take_words(request))
        words.append({.text = toQt(item.text), .line = int(item.line), .place = QRectF(item.x, item.y, item.width, item.height)});
    return words;
}

void CoreClient::closeEyes()
{
    (*d->core)->close_eyes();
}

quint64 CoreClient::loadLater(const QString &account, const QString &conversationKey)
{
    return (*d->core)->load_later(Utf8(account), Utf8(conversationKey));
}

QList<LaterRow> CoreClient::takeLater(quint64 request)
{
    QList<LaterRow> rows;
    for (const ffi::LaterItem &item : (*d->core)->take_later(request))
        rows.append({.id = item.id, .due = item.due_ms, .text = toQt(item.text), .missed = item.missed});
    return rows;
}

quint64 CoreClient::sendLaterNow(const QString &account, qint64 id)
{
    return (*d->core)->send_later_now(Utf8(account), id);
}

quint64 CoreClient::removeLater(const QString &account, qint64 id)
{
    return (*d->core)->remove_later(Utf8(account), id);
}

quint64 CoreClient::loadPins(const QString &account, const QString &conversationKey)
{
    return (*d->core)->load_pins(Utf8(account), Utf8(conversationKey));
}

quint64 CoreClient::pinMessage(const QString &account, const QString &conversationKey, qint64 localId, const QString &words)
{
    return (*d->core)->pin_message(Utf8(account), Utf8(conversationKey), localId, Utf8(words));
}

quint64 CoreClient::pinItem(const QString &account, const QString &conversationKey, bool isPoll, const QString &item)
{
    return (*d->core)->pin_item(Utf8(account), Utf8(conversationKey), isPoll, Utf8(item));
}

quint64 CoreClient::pinFirst(const QString &account, const QString &conversationKey, const QString &id)
{
    return (*d->core)->pin_first(Utf8(account), Utf8(conversationKey), Utf8(id));
}

quint64 CoreClient::releasePin(const QString &account, const QString &conversationKey, const QString &id)
{
    return (*d->core)->release_pin(Utf8(account), Utf8(conversationKey), Utf8(id));
}

QList<PinRow> CoreClient::takePins(quint64 request)
{
    QList<PinRow> rows;
    for (const ffi::PinItem &item : (*d->core)->take_pins(request))
        rows.append({.id = toQt(item.id), .isNote = item.is_note, .isPoll = item.is_poll, .message = toQt(item.message), .creator = toQt(item.creator), .created = item.created_ms});
    return rows;
}

quint64 CoreClient::findOriginal(const QString &account, const QString &conversationKey, const Quote &quote)
{
    return (*d->core)->find_original(Utf8(account), Utf8(conversationKey), Utf8(quote.serverId), Utf8(quote.clientId));
}

qint64 CoreClient::takePlace(quint64 request)
{
    return (*d->core)->take_place(request);
}

quint64 CoreClient::loadExactly(const QString &account, const QString &url, const QString &sum)
{
    return (*d->core)->load_exactly(Utf8(account), Utf8(url), Utf8(sum));
}

QByteArray CoreClient::takeBytes(quint64 request)
{
    const rust::Vec<uint8_t> bytes = (*d->core)->take_bytes(request);
    return QByteArray(reinterpret_cast<const char *>(bytes.data()), qsizetype(bytes.size()));
}

quint64 CoreClient::loadBankCard(const QString &account, const QString &url)
{
    return (*d->core)->load_bank_card(Utf8(account), Utf8(url));
}

QByteArray CoreClient::accountCode(const QString &bin, const QString &number)
{
    const rust::Vec<uint8_t> code = ffi::account_code(Utf8(bin), Utf8(number));
    return QByteArray(reinterpret_cast<const char *>(code.data()), qsizetype(code.size()));
}

BankCard CoreClient::takeBankCard(quint64 request)
{
    const ffi::BankCardItem item = (*d->core)->take_bank_card(request);
    const QByteArray code(reinterpret_cast<const char *>(item.code.data()), qsizetype(item.code.size()));
    return {.bank = toQt(item.bank), .number = toQt(item.number), .holder = toQt(item.holder), .code = code};
}

quint64 CoreClient::loadAccountSettings(const QString &account)
{
    return (*d->core)->load_account_settings(Utf8(account));
}

quint64 CoreClient::changeSetting(const QString &account, const QString &name, qint64 value)
{
    return (*d->core)->change_setting(Utf8(account), Utf8(name), value);
}

AccountSettings CoreClient::takeAccountSettings(quint64 request)
{
    const ffi::AccountSettingsItem item = (*d->core)->take_account_settings(request);
    AccountSettings settings{.known = item.known, .values = {}};
    for (const ffi::SettingItem &one : item.values)
        settings.values.insert(toQt(one.name), qlonglong(one.value));
    return settings;
}

quint64 CoreClient::loadMembers(const QString &account, const QString &groupId)
{
    return (*d->core)->load_members(Utf8(account), Utf8(groupId));
}

QList<ContactRow> CoreClient::takeMembers(quint64 request)
{
    QList<ContactRow> members;
    for (const ffi::ContactItem &item : (*d->core)->take_members(request))
        members.append({.key = toQt(item.key), .name = toQt(item.name), .avatar = toQt(item.avatar)});
    return members;
}

quint64 CoreClient::loadPicture(const QString &account, const QString &url, const Frame &frame)
{
    return (*d->core)->load_picture(Utf8(account), Utf8(url),
                                    {.width = quint32(qMax(0, frame.size.width())),
                                     .height = quint32(qMax(0, frame.size.height())),
                                     .fill = frame.fill,
                                     .radius = quint32(qMax(0, frame.radius))});
}

// The image uses the pixels where they are and frees them at the end.
static QImage toImage(ffi::PictureItem &&pixels, QImage::Format format)
{
    auto item = std::make_unique<ffi::PictureItem>(std::move(pixels));
    if (item->width == 0)
        return {};
    ffi::PictureItem *owned = item.release();
    return QImage(owned->pixels.data(), int(owned->width), int(owned->height), qsizetype(owned->width) * 4,
                  format, [](void *pixels) { delete static_cast<ffi::PictureItem *>(pixels); }, owned);
}

QImage CoreClient::takePicture(quint64 request)
{
    return toImage((*d->core)->take_picture(request), QImage::Format_RGBA8888_Premultiplied);
}

QImage CoreClient::takeCallPicture()
{
    return toImage((*d->core)->take_call_picture(), QImage::Format_RGBA8888_Premultiplied);
}

QImage CoreClient::takePartnerPicture(quint32 partner)
{
    return toImage((*d->core)->take_partner_picture(partner), QImage::Format_RGBA8888_Premultiplied);
}

QImage CoreClient::takeOwnPicture()
{
    return toImage((*d->core)->take_own_picture(), QImage::Format_RGBA8888_Premultiplied);
}

void CoreClient::showInCall(bool shows)
{
    (*d->core)->show_in_call(shows);
}

void CoreClient::showScreenInCall(int index, const QRect &place)
{
    (*d->core)->show_screen_in_call(index, place.x(), place.y(), place.width(), place.height());
}

void CoreClient::limitPictures(int megabytes)
{
    (*d->core)->limit_pictures(quint32(qMax(0, megabytes)));
}

void CoreClient::fetchAhead(const QString &account, bool ahead)
{
    (*d->core)->fetch_ahead(Utf8(account), ahead);
}

void CoreClient::takeCalls(const QString &account, bool taken)
{
    (*d->core)->take_calls(Utf8(account), taken);
}

void CoreClient::takeGroupCalls(bool taken)
{
    (*d->core)->take_group_calls(taken);
}

quint64 CoreClient::findDevices()
{
    return (*d->core)->find_devices();
}

QList<DeviceRow> CoreClient::takeDevices(quint64 request)
{
    QList<DeviceRow> devices;
    for (const ffi::DeviceItem &item : (*d->core)->take_devices(request)) {
        const auto sort = item.sort == ffi::DeviceSort::Microphone    ? DeviceRow::Microphone
                          : item.sort == ffi::DeviceSort::Loudspeaker ? DeviceRow::Loudspeaker
                                                                      : DeviceRow::Camera;
        devices.append({sort, toQt(item.id), toQt(item.name)});
    }
    return devices;
}

void CoreClient::chooseDevice(DeviceRow::Sort sort, const QString &id)
{
    const auto of = sort == DeviceRow::Microphone    ? ffi::DeviceSort::Microphone
                    : sort == DeviceRow::Loudspeaker ? ffi::DeviceSort::Loudspeaker
                                                     : ffi::DeviceSort::Camera;
    (*d->core)->choose_device(of, Utf8(id));
}

void CoreClient::allowOpenH264(bool allowed)
{
    (*d->core)->allow_openh264(allowed);
}

void CoreClient::tapeCall(const QString &base)
{
    (*d->core)->tape_call(Utf8(base));
}

QImage CoreClient::takeFilmPicture(quint64 film)
{
    return toImage((*d->core)->take_film_picture(film), QImage::Format_RGBA8888_Premultiplied);
}

quint64 CoreClient::saveFile(const QString &account, const QString &url, const QString &folder,
                             const QString &name)
{
    return (*d->core)->save_file(Utf8(account), Utf8(url), Utf8(folder), Utf8(name));
}

QString CoreClient::takePath(quint64 request)
{
    return toQt((*d->core)->take_path(request));
}

double CoreClient::progress(quint64 request) const
{
    const ffi::TransferItem item = (*d->core)->progress(request);
    return item.all > 0 ? qMin(1.0, double(item.done) / double(item.all)) : -1;
}

void CoreClient::cancel(quint64 request)
{
    (*d->core)->cancel(request);
}

void CoreClient::tellFakeServer(const QString &action, const QString &argument)
{
    (*d->core)->tell_fake_server(Utf8(action), Utf8(argument));
}

quint64 CoreClient::runTestHook(TestHook hook)
{
    switch (hook) {
    case TestHook::Panic:
        return (*d->core)->run_test_hook(ffi::TestHook::Panic);
    case TestHook::KeepMarking:
        return (*d->core)->run_test_hook(ffi::TestHook::KeepMarking);
    case TestHook::OutliveClient:
        return (*d->core)->run_test_hook(ffi::TestHook::OutliveClient);
    }
    Q_UNREACHABLE_RETURN(0);
}

void CoreClient::deliverChanges()
{
    for (const ffi::ChangeItem &change : (*d->core)->take_changes()) {
        switch (change.kind) {
        case ffi::ChangeKind::Accounts:
            emit accountsChanged();
            break;
        case ffi::ChangeKind::Login:
            emit loginChanged(change.request);
            break;
        case ffi::ChangeKind::Conversations:
            emit conversationsChanged(toQt(change.account));
            break;
        case ffi::ChangeKind::Contacts:
            emit contactsChanged(toQt(change.account));
            break;
        case ffi::ChangeKind::Messages:
            emit messagesChanged(toQt(change.account), toQt(change.conversation));
            break;
        case ffi::ChangeKind::Typing:
            emit typing(toQt(change.account), toQt(change.conversation), toQt(change.person));
            break;
        case ffi::ChangeKind::Later:
            emit laterChanged(toQt(change.account));
            break;
        case ffi::ChangeKind::Reminders:
            emit remindersChanged(toQt(change.account));
            break;
        case ffi::ChangeKind::Progress:
            emit progressed(change.request);
            break;
        case ffi::ChangeKind::Sending:
            emit sendingChanged(toQt(change.account));
            break;
        case ffi::ChangeKind::Call:
            emit callChanged();
            break;
        case ffi::ChangeKind::CommandDone:
            emit commandDone(change.request, change.error);
            break;
        }
    }
}
