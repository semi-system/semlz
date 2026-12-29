#include "MessageModel.h"

#include "BankNumbers.h"
#include "ContentText.h"
#include "FaceSheet.h"
#include "Faces.h"
#include "ForeignText.h"
#include "Language.h"
#include "LinkDoubt.h"
#include "Looks.h"
#include "PictureProvider.h"
#include "Preferences.h"
#include "TimeText.h"

#include <QClipboard>
#include <QDesktopServices>
#include <QFileInfo>
#include <QDir>
#include <QGuiApplication>
#include <QImage>
#include <QMimeData>
#include <QProcess>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QUrl>

#include <algorithm>

using namespace Qt::StringLiterals;

static QString pictureOf(const QByteArray &png)
{
    return png.isEmpty() ? QString() : u"data:image/png;base64,"_s + QString::fromLatin1(png.toBase64());
}

// Messages further apart than this do not belong together, and the time is told again.
static constexpr qint64 GroupGapMs = 15 * 60 * 1000;

MessageModel::MessageModel(CoreClient *core, QObject *parent) : RowModel(parent), m_core(core)
{
    connect(&Language::instance(), &Language::changed, this, [this] {
        if (!m_pictureSpace.isEmpty())
            measurePictures();
    });
    const auto redraw = [this] {
        if (!m_rows.isEmpty())
            emit dataChanged(index(0), index(int(m_rows.size()) - 1), {StyledRole});
    };
    connect(&FaceSheet::instance(), &FaceSheet::changed, this, redraw);
    // Faces are as large as the letters beside them.
    connect(&Preferences::instance(), &Preferences::changed, this, [redraw, size = Preferences::instance().textSize()]() mutable {
        if (std::exchange(size, Preferences::instance().textSize()) != size)
            redraw();
    });
    m_typing.setSingleShot(true);
    connect(&m_typing, &QTimer::timeout, this, [this] {
        forgetWriters([](const Writer &writer) { return writer.until.hasExpired(); });
    });
    if (!core)
        return;
    connect(core, &CoreClient::typing, this, [this](const QString &account, const QString &key, const QString &person) {
        if (account != m_account || key != m_conversationKey)
            return;
        // They tell it again every few seconds as long as they go on.
        const auto known = std::ranges::find(m_writers, person, &Writer::id);
        Writer &writer = known == m_writers.end() ? m_writers.emplaceBack(person) : *known;
        writer.until.setRemainingTime(6000);
        loadMembers();
        forgetWriters([](const Writer &) { return false; });
    });
    connect(core, &CoreClient::messagesChanged, this,
            [this](const QString &account, const QString &key) {
                if (account != m_account || key != m_conversationKey)
                    return;
                const qint64 newest = m_rows.isEmpty() ? 0 : m_rows.first().localId;
                setRows(m_core->messageWindow(account, key));
                markRead();
                // What was being written has arrived.
                if (!m_rows.isEmpty() && m_rows.first().localId != newest) {
                    const QString sender = m_rows.first().senderId;
                    const bool direct = m_conversationKey.startsWith(u"d:") && !m_rows.first().outgoing;
                    forgetWriters([&](const Writer &writer) { return direct || writer.id == sender; });
                }
            });
    // Somebody may have another name now.
    connect(core, &CoreClient::contactsChanged, this, [this](const QString &account) {
        if (account == m_account && !m_conversationKey.isEmpty())
            setRows(m_core->messageWindow(m_account, m_conversationKey));
    });
    connect(core, &CoreClient::sendingChanged, this, [this](const QString &account) {
        if (account != m_account)
            return;
        for (qsizetype row = 0; row < m_rows.size(); ++row) {
            if (m_rows[row].state == MessageRow::Sending && m_rows[row].kind != MessageKind::Text)
                emit dataChanged(index(int(row)), index(int(row)), {ProgressRole});
        }
    });
    connect(core, &CoreClient::conversationsChanged, this, [this](const QString &account) {
        if (account == m_account)
            lookWhetherEncrypted();
    });
    connect(this, &MessageModel::conversationKeyChanged, this, &MessageModel::lookWhetherEncrypted);
    connect(this, &MessageModel::accountChanged, this, &MessageModel::lookWhetherEncrypted);
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_measuring) {
            m_measuring = 0;
            m_pictureSpace = sizeText(m_core->takeSize(request));
            emit pictureSpaceChanged();
        } else if (request == m_clearing) {
            m_clearing = 0;
            measurePictures();
        }
        if (const QString url = m_bankCardRequests.take(request); !url.isEmpty()) {
            const ::BankCard card = m_core->takeBankCard(request);
            QVariantMap shown;
            if (!errorCode && !card.bank.isEmpty())
                shown = {{u"bank"_s, card.bank}, {u"number"_s, card.number}, {u"holder"_s, card.holder},
                         {u"code"_s, pictureOf(card.code)}};
            m_bankCards.insert(url, shown);
            for (qsizetype row = 0; row < m_rows.size(); ++row) {
                if (m_rows[row].kind == MessageKind::BankCard && m_rows[row].attachment.url == url)
                    emit dataChanged(index(int(row)), index(int(row)), {BankCardRole});
            }
        }
        if (const auto wanted = m_translations.constFind(request); wanted != m_translations.constEnd()) {
            const qint64 localId = *wanted;
            m_translations.erase(wanted);
            const bool amongMany = m_batchRequests.remove(request);
            if (!errorCode)
                showTranslation(localId, m_core->takeTranslation(request));
            else if (!amongMany)
                emit actionFailed(Translating);
            else if (errorCode == CoreClient::RejectedError)
                m_untranslatable.insert(localId); // Too long, for example. The others may still work.
            else {
                // Asking on would only make it worse. Told once, although more are on their way.
                m_batchQueue.clear();
                if (!std::exchange(m_batchFailed, true))
                    emit actionFailed(TranslatingAll);
            }
            goOnTranslating();
        }
        if (request == m_codeRequest) {
            m_codeRequest = 0;
            m_safetyCode = errorCode ? QString() : m_core->takeSafetyCode(request);
            emit safetyCodeChanged();
        }
        if (request == m_membersRequest) {
            m_membersRequest = 0;
            for (const ContactRow &member : m_core->takeMembers(request))
                m_members.append(QVariantMap{{u"id"_s, member.key.sliced(2)},
                                             {u"name"_s, member.name},
                                             {u"avatar"_s, PictureProvider::source(m_account, member.avatar)}});
            emit membersChanged();
            emit typingChanged(); // Their names are known now.
        }
        if (const auto action = m_actions.constFind(request); action != m_actions.constEnd()) {
            const Action what = *action;
            m_actions.erase(action);
            const int turns = m_copyTurns.take(request);
            const auto [address, purpose] = m_saving.take(request);
            if (errorCode)
                emit actionFailed(what);
            else if (what == Forwarding)
                emit forwarded();
            else if (what == Saving)
                kept(address, m_core->takePath(request), purpose);
            else if (what == Copying)
                QGuiApplication::clipboard()->setImage(m_core->takePicture(request).transformed(QTransform().rotate(90 * turns)));
            else if (what == Finding && m_soughtIn == m_conversationKey)
                openAt(m_conversationKey, m_core->takePlace(request));
        }
        if (const Sending sent = m_sending.take(request); errorCode && !sent.text.isEmpty()) {
            keepDraft(sent.conversation, joined(sent.text, draft(sent.conversation)));
            emit sendFailed(sent.conversation, sent.text);
        }
        if (request != m_loading)
            return;
        if (const qint64 sought = std::exchange(m_sought, 0)) {
            setLoading(0);
            if (errorCode)
                open(); // It is gone. The conversation is still worth showing.
            else
                emit arrived(sought);
            return;
        }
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
    // Another account counts its messages from 1 as well.
    m_translated.clear();
    m_untranslatable.clear();
    m_translations.clear();
    m_batchRequests.clear();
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
    m_sought = 0;
    m_batchQueue.clear();
    forgetWriters([](const Writer &) { return true; });
    m_toldTyping.invalidate();
    if (m_core)
        m_core->cancel(m_membersRequest);
    m_membersRequest = 0;
    m_members.clear();
    emit membersChanged();
    clearRows(m_rows);
    m_revealed.clear();
    m_direction = Direction::None;
    m_atOldest = false;
    m_atNewest = true;
    const bool chosen = m_core && !m_account.isEmpty() && !m_conversationKey.isEmpty();
    setLoading(chosen ? m_core->openConversation(m_account, m_conversationKey) : 0);
}

void MessageModel::openAt(const QString &key, qint64 localId)
{
    if (!m_core)
        return;
    if (key != m_conversationKey)
        setConversationKey(key);
    m_direction = Direction::None;
    m_reopened = false;
    m_atOldest = false;
    m_atNewest = false;
    m_sought = localId;
    setLoading(m_core->openAt(m_account, m_conversationKey, localId));
}

QVariantList MessageModel::seenBy(const QStringList &ids) const
{
    QVariantList people;
    for (const QString &id : ids) {
        const auto known = std::ranges::find_if(m_members, [&](const QVariant &member) { return member.toMap()[u"id"_s] == id; });
        people.append(known != m_members.end() ? *known : QVariantMap{{u"id"_s, id}, {u"name"_s, QString()}, {u"avatar"_s, QString()}});
    }
    return people;
}

QStringList MessageModel::writers() const
{
    QStringList names;
    for (const Writer &writer : m_writers) {
        QString name = seenBy({writer.id}).first().toMap()[u"name"_s].toString();
        if (name.isEmpty()) {
            const auto row = std::ranges::find(m_rows, writer.id, &MessageRow::senderId);
            name = row == m_rows.end() ? QString() : row->senderName;
        }
        names.append(name);
    }
    return names;
}

void MessageModel::forgetWriters(const std::function<bool(const Writer &)> &which)
{
    m_writers.removeIf(which);
    if (m_writers.isEmpty())
        m_typing.stop();
    else
        m_typing.start(std::max<int>(1, int(std::ranges::min(m_writers, {}, &Writer::until).until.remainingTime()) + 1));
    emit typingChanged();
}

void MessageModel::openQuoted(qint64 localId)
{
    if (const MessageRow *row = find(localId))
        openOriginal(row->quote);
}

void MessageModel::openOriginal(const Quote &quote)
{
    if (!m_core || !quote.isAny())
        return;
    m_soughtIn = m_conversationKey;
    m_actions.insert(m_core->findOriginal(m_account, m_conversationKey, quote), Finding);
}

void MessageModel::encrypt()
{
    if (m_core && !m_conversationKey.isEmpty() && !m_encrypted)
        m_actions.insert(m_core->encrypt(m_account, m_conversationKey), Encrypting);
}

void MessageModel::loadSafetyCode()
{
    m_safetyCode.clear();
    emit safetyCodeChanged();
    if (m_core && m_encrypted)
        m_codeRequest = m_core->loadSafetyCode(m_account, m_conversationKey);
}

void MessageModel::trust()
{
    if (m_core && m_doubted)
        m_core->trust(m_account, m_conversationKey);
}

void MessageModel::lookWhetherEncrypted()
{
    const bool encrypted = m_core && !m_conversationKey.isEmpty() && m_core->isEncrypted(m_account, m_conversationKey);
    const bool doubted = encrypted && m_core->isDoubted(m_account, m_conversationKey);
    const bool other = std::exchange(m_encrypted, encrypted) != encrypted;
    if (std::exchange(m_doubted, doubted) != doubted || other)
        emit encryptedChanged();
}

void MessageModel::setRecalledStyle(const QString &style)
{
    if (style == m_recalledStyle)
        return;
    m_recalledStyle = style;
    showAnew();
}

void MessageModel::setShowRemoved(bool show)
{
    if (show == m_showRemoved)
        return;
    m_showRemoved = show;
    showAnew();
}

// Other rows than before may be left out.
void MessageModel::showAnew()
{
    emit recalledStyleChanged();
    if (m_core && !m_conversationKey.isEmpty())
        setRows(m_core->messageWindow(m_account, m_conversationKey));
    if (!m_rows.isEmpty())
        emit dataChanged(index(0), index(int(m_rows.size()) - 1));
}

void MessageModel::measurePictures()
{
    if (m_core)
        m_measuring = m_core->measurePictures(m_account);
}

void MessageModel::clearPictures()
{
    if (m_core)
        m_clearing = m_core->clearPictures(m_account);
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
        m_core->markRead(m_account, m_conversationKey, m_tellSeen);
}

void MessageModel::send(const QString &text, qint64 replyTo, const QVariantList &people, const QVariantList &styles, qint64 due,
                        const QVariantMap &page)
{
    const QString trimmed = text.trimmed();
    if (!m_core || trimmed.isEmpty() || m_conversationKey.isEmpty())
        return;
    // A name counts as a call only as long as it stands in the text as it was chosen. The same person
    // may be called several times.
    QList<Mention> mentions;
    for (const QVariant &entry : people) {
        const QVariantMap person = entry.toMap();
        const QString name = u'@' + person[u"name"_s].toString();
        const auto taken = [&](qsizetype start) {
            return std::ranges::any_of(mentions, [&](const Mention &known) {
                return start < known.start + known.length && known.start < start + name.size();
            });
        };
        qsizetype start = trimmed.indexOf(name);
        while (start >= 0 && taken(start))
            start = trimmed.indexOf(name, start + 1);
        if (start >= 0)
            mentions.append({.userId = person[u"id"_s].toString(), .start = quint32(start), .length = quint32(name.size())});
    }
    std::ranges::sort(mentions, {}, &Mention::start);
    QList<Style> looks;
    const qsizetype before = text.indexOf(trimmed);
    for (const QVariant &entry : styles) {
        const QVariantMap style = entry.toMap();
        const qsizetype start = style[u"start"_s].toLongLong() - before;
        const qsizetype from = std::max<qsizetype>(0, start);
        const qsizetype to = std::min<qsizetype>(trimmed.size(), start + style[u"length"_s].toLongLong());
        if (from < to)
            looks.append({.start = quint32(from), .length = quint32(to - from), .look = style[u"look"_s].toString()});
    }
    // The service has no room for the rest in a message with a link. The text may also have changed since.
    const bool plain = !replyTo && !due && looks.isEmpty() && !m_encrypted;
    const QList<WebLink> links = plain && !page.isEmpty() ? linksIn(trimmed) : QList<WebLink>();
    const bool linked = !links.isEmpty() && links.first().url == page[u"url"_s].toString();
    const quint64 request = linked
        ? m_core->sendLink(m_account, m_conversationKey, trimmed, mentions,
                           {.url = page[u"url"_s].toString(), .title = page[u"title"_s].toString(), .description = page[u"description"_s].toString(),
                            .site = page[u"site"_s].toString(), .picture = page[u"thumb"_s].toString()})
        : m_core->sendText(m_account, m_conversationKey, trimmed, replyTo, mentions, looks, due);
    m_sending.insert(request, {draftName(), trimmed});
    m_toldTyping.invalidate();
}

void MessageModel::loadMembers()
{
    if (m_core && !m_membersRequest && m_members.isEmpty() && m_conversationKey.startsWith(u"g:"))
        m_membersRequest = m_core->loadMembers(m_account, m_conversationKey.sliced(2));
}

void MessageModel::wrote()
{
    if (!m_core || !m_tellTyping || m_conversationKey.isEmpty() || (m_toldTyping.isValid() && m_toldTyping.elapsed() < 4000))
        return;
    m_toldTyping.start();
    m_core->tellTyping(m_account, m_conversationKey);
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

void MessageModel::sendGif(const GifRef &gif)
{
    if (m_core && !m_conversationKey.isEmpty())
        m_core->sendGif(m_account, m_conversationKey, gif);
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
        if (!urls.isEmpty())
            return urls;
    }
    // Text comes first: some programs add a picture of it. But browsers add the address of a picture to it.
    const QString text = copied->text().trimmed();
    static const QRegularExpression address(u"^(https?|data|blob|file):\\S+$"_s, QRegularExpression::CaseInsensitiveOption);
    const bool isAddress = address.match(text).hasMatch()
        && (copied->html().isEmpty() || copied->html().contains(u"<img"_s, Qt::CaseInsensitive));
    if (!copied->hasImage() || !(text.isEmpty() || isAddress))
        return {};
    const QUrl kept = keepPicture(qvariant_cast<QImage>(copied->imageData()));
    return kept.isEmpty() ? QList<QUrl>{} : QList<QUrl>{kept};
}

QUrl MessageModel::keepPicture(const QImage &image)
{
    // Kept for a while, because sending may have to be tried again.
    const QDir folder(QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + u"/copied"_s);
    folder.mkpath(u"."_s);
    const QDateTime now = QDateTime::currentDateTime();
    for (const QFileInfo &old : folder.entryInfoList(QDir::Files)) {
        if (old.lastModified().daysTo(now) > 7)
            QFile::remove(old.filePath());
    }
    const QString path = folder.filePath(now.toString(u"'Picture' yyyy-MM-dd HH-mm-ss-zzz'.png'"_s));
    return !image.isNull() && image.save(path) ? QUrl::fromLocalFile(path) : QUrl();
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

void MessageModel::translate(qint64 localId)
{
    if (m_translated.contains(localId))
        showTranslation(localId, {});
    else if (m_core && !m_translations.values().contains(localId))
        m_translations.insert(m_core->translate(m_account, localId, Language::instance().code()), localId);
}

void MessageModel::showTranslation(qint64 localId, const QString &text)
{
    if (text.isEmpty())
        m_translated.remove(localId);
    else
        m_translated.insert(localId, text);
    if (const int row = rowOf(localId); row >= 0) {
        emit aboutToUpdate();
        emit dataChanged(index(row), index(row), {TranslatedRole});
        emit updated();
    }
}

// Whether a translation may be asked for at all. What only two people can read is not shown to the service.
bool MessageModel::isTranslatable(const MessageRow &row) const
{
    return (row.kind == MessageKind::Text || row.kind == MessageKind::Link) && !row.recalled && !m_encrypted;
}

// Newest first.
QList<qint64> MessageModel::foreignRows()
{
    const QString language = Language::instance().code();
    const QHash<QString, bool> before = std::exchange(m_foreign, {});
    const bool isSame = std::exchange(m_foreignTo, language) == language;
    QList<qint64> ids;
    for (const Shown &row : m_rows) {
        if (row.outgoing || !isTranslatable(row))
            continue;
        const auto known = isSame ? before.constFind(row.body) : before.constEnd();
        const bool foreign = known != before.constEnd() ? *known : isForeign(language, row.body);
        m_foreign.insert(row.body, foreign);
        if (foreign && !m_translated.contains(row.localId) && !m_untranslatable.contains(row.localId))
            ids.append(row.localId);
    }
    return ids;
}

void MessageModel::translateAll(const QVariantList &onScreen)
{
    if (!m_core)
        return;
    if (m_batch != Running) {
        m_batchLeft = MostAtOnce;
        m_batchFailed = false;
    }
    m_batchQueue = foreignRows();
    m_batchQueue.removeIf([this](qint64 id) { return m_translations.values().contains(id); });
    std::ranges::stable_partition(m_batchQueue, [&](qint64 id) { return onScreen.contains(QVariant(id)); });
    goOnTranslating();
}

void MessageModel::stopTranslating()
{
    m_batchQueue.clear();
    lookForForeign();
}

void MessageModel::hideTranslations()
{
    m_batchQueue.clear();
    emit aboutToUpdate();
    for (int row = 0; row < m_rows.size(); ++row) {
        if (m_translated.remove(m_rows[row].localId))
            emit dataChanged(index(row), index(row), {TranslatedRole});
    }
    emit updated();
    lookForForeign();
}

void MessageModel::goOnTranslating()
{
    while (m_batchLeft > 0 && !m_batchQueue.isEmpty() && m_batchRequests.size() < TogetherAtMost) {
        const qint64 localId = m_batchQueue.takeFirst();
        const quint64 request = m_core->translate(m_account, localId, Language::instance().code());
        m_translations.insert(request, localId);
        m_batchRequests.insert(request);
        --m_batchLeft;
    }
    if (!m_batchLeft)
        m_batchQueue.clear();
    lookForForeign();
}

void MessageModel::lookForForeign()
{
    const auto isShown = [this](const Shown &row) { return m_translated.contains(row.localId); };
    const Batch now = !m_batchQueue.isEmpty() || !m_batchRequests.isEmpty() ? Running
        : !foreignRows().isEmpty()                                          ? Offered
        : std::ranges::any_of(m_rows, isShown)                              ? Translated
                                                                            : NothingForeign;
    if (std::exchange(m_batch, now) != now)
        emit batchChanged();
}

QList<qint64> MessageModel::oldestFirst(const QVariantList &localIds) const
{
    QList<qint64> ids;
    for (const QVariant &id : localIds)
        ids.append(id.toLongLong());
    std::ranges::stable_sort(ids, std::ranges::greater(), [this](qint64 id) { return rowOf(id); });
    return ids;
}

QVariantList MessageModel::recallable(const QVariantList &localIds) const
{
    QVariantList ids;
    for (const QVariant &id : localIds) {
        const MessageRow *row = find(id.toLongLong());
        if (row && row->outgoing && row->onServer && row->answerable && !row->recalled)
            ids.append(id);
    }
    return ids;
}

void MessageModel::recall(const QVariantList &localIds)
{
    if (m_core && !localIds.isEmpty())
        m_actions.insert(m_core->recall(m_account, oldestFirst(localIds)), Recalling);
}

void MessageModel::hide(const QVariantList &localIds)
{
    if (m_core && !localIds.isEmpty())
        m_actions.insert(m_core->hide(m_account, oldestFirst(localIds)), Hiding);
}

void MessageModel::bringBack(const QVariantList &localIds)
{
    if (m_core && !localIds.isEmpty())
        m_actions.insert(m_core->bringBack(m_account, oldestFirst(localIds)), Hiding);
}

void MessageModel::forward(const QVariantList &localIds, const QStringList &conversationKeys)
{
    if (m_core && !localIds.isEmpty() && !conversationKeys.isEmpty())
        m_actions.insert(m_core->forward(m_account, oldestFirst(localIds), conversationKeys), Forwarding);
}

void MessageModel::sendContacts(const QStringList &personKeys)
{
    if (!m_core || m_conversationKey.isEmpty())
        return;
    for (const QString &key : personKeys)
        m_actions.insert(m_core->sendContact(m_account, m_conversationKey, key.sliced(2)), SendingContact);
}

void MessageModel::copy(const QVariantList &localIds) const
{
    QList<const MessageRow *> rows;
    for (const qint64 id : oldestFirst(localIds)) {
        const MessageRow *row = find(id);
        if (row && !row->body.isEmpty() && (!row->recalled || isRevealed(*row)))
            rows.append(row);
    }
    const bool several = std::ranges::any_of(rows, [&](const MessageRow *row) {
        return row->outgoing != rows.first()->outgoing || row->senderId != rows.first()->senderId;
    });
    QStringList lines;
    for (const MessageRow *row : rows) {
        const QString name = row->outgoing ? words(u"person.yourself"_s) : row->senderName;
        lines.append(several && !name.isEmpty() ? name + u": " + row->body : row->body);
    }
    if (!lines.isEmpty())
        QGuiApplication::clipboard()->setText(lines.join(u'\n'));
}

QVariantMap MessageModel::quoted(qint64 localId) const
{
    const MessageRow *row = find(localId);
    if (!row)
        return {};
    return {{u"localId"_s, localId},
            {u"name"_s, row->outgoing ? words(u"person.yourself"_s) : row->senderName},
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
    return !row.removed && hasContent(row) && (m_recalledStyle == u"show" || m_revealed.contains(row.localId));
}

// What stands in the bubble. Files and links have a card of their own.
QString MessageModel::textOf(const MessageRow &row) const
{
    if (row.recalled && !isRevealed(row))
        return words(row.removed ? u"content.removed"_s : u"content.recalled"_s);
    switch (row.kind) {
    case MessageKind::File:
    case MessageKind::Voice:
    case MessageKind::Sticker:
    case MessageKind::Gif:
    case MessageKind::Contact:
    case MessageKind::Location:
    case MessageKind::Reminder:
    case MessageKind::BankCard:
    case MessageKind::Poll:
    case MessageKind::Call:
        return {};
    case MessageKind::Photo:
    case MessageKind::Video:
        return withFaces(row.body);
    case MessageKind::Drawn:
        if (row.attachment.name == u"bill") {
            const QString each = Language::instance().locale().toString(row.attachment.size);
            return QStringList{row.outgoing ? words(u"bill.askedByMe"_s) : words(u"bill.asked"_s, {{u"name"_s, row.senderName}}),
                               words(u"bill.each"_s, {{u"amount"_s, each}}), row.body.section(u'\n', 1), words(u"bill.onThePhone"_s)}.join(u'\n');
        }
        return row.attachment.name == u"reminder" ? row.body : row.body + u'\n' + words(u"content.onThePhone"_s);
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
    // Known before the first row changes: a view reads each row at once, whatever the others are then.
    const QHash<qint64, Place> before = std::exchange(m_places, placesIn(newestFirst));
    replaceRows(m_rows, newestFirst, [](const Shown &row) { return row.localId; });
    // A new neighbour changes how a row looks although the row itself is the same.
    for (qsizetype row = 0; row < m_rows.size(); ++row) {
        const auto old = before.constFind(m_rows[row].localId);
        if (old != before.constEnd() && *old != placeOf(m_rows[row]))
            emit dataChanged(index(int(row)), index(int(row)), {FirstInGroupRole, LastInGroupRole, DayRole});
    }
    emit updated();
    lookForForeign();
}

// Pictures of one album that follow each other. One in trouble stays alone, so that it can be repaired.
QList<MessageModel::Shown> MessageModel::joined(const QList<MessageRow> &oldestFirst) const
{
    const auto fits = [](const MessageRow &row) {
        return row.kind == MessageKind::Photo && !row.attachment.album.isEmpty() && !row.recalled
            && (row.state == MessageRow::Sent || row.state == MessageRow::Sending);
    };
    QList<Shown> rows;
    rows.reserve(oldestFirst.size());
    for (const MessageRow &row : oldestFirst) {
        if (row.removed ? !m_showRemoved : row.recalled && m_recalledStyle == u"hide")
            continue;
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
    // A film is no picture, and may be large.
    const bool isPicture = row.kind != MessageKind::Video;
    return {{u"localId"_s, row.localId},
            {u"source"_s, PictureProvider::source(m_account, file.thumb.isEmpty() && isPicture ? file.url : file.thumb)},
            // The service may have only one of them any more.
            {u"otherwise"_s, isPicture && !file.thumb.isEmpty() && file.thumb != file.url ? PictureProvider::source(m_account, file.url) : QString()},
            {u"strip"_s, row.kind == MessageKind::Sticker ? PictureProvider::strip(m_account, file.url) : QString()},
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

QVariantMap MessageModel::readable(qint64 localId) const
{
    const MessageRow *row = find(localId);
    return row ? readableOf(*row) : QVariantMap();
}

QVariantMap MessageModel::readableOf(const MessageRow &message)
{
    constexpr quint64 Largest = 200u << 20; // As in PdfPages.
    const auto &file = message.attachment;
    if (message.kind != MessageKind::File || !file.url.startsWith(u"http") || file.size > Largest || !file.name.endsWith(u".pdf", Qt::CaseInsensitive))
        return {};
    return {{u"url"_s, file.url}, {u"name"_s, file.name}};
}

void MessageModel::saveFile(qint64 localId)
{
    if (const MessageRow *row = find(localId))
        saveFileOf(*row);
}

void MessageModel::copyPicture(qint64 localId)
{
    const MessageRow *row = find(localId);
    if (m_core && row && !row->attachment.url.isEmpty())
        m_actions.insert(m_core->loadPicture(m_account, row->attachment.url, {}), Copying);
}

void MessageModel::copyShown(const QString &source, int turns)
{
    const QString url = PictureProvider::parts(source).second;
    if (!m_core || url.isEmpty())
        return;
    const quint64 request = m_core->loadPicture(m_account, url, {});
    m_actions.insert(request, Copying);
    m_copyTurns.insert(request, turns);
}

void MessageModel::savePicture(const QString &source)
{
    MessageRow picture;
    picture.kind = MessageKind::Photo;
    picture.timestamp = QDateTime::currentMSecsSinceEpoch();
    picture.attachment.url = PictureProvider::parts(source).second;
    saveFileOf(picture);
}

void MessageModel::saveFileOf(const MessageRow &message)
{
    save(message, Keeping);
}

QString MessageModel::nameFor(const MessageRow &message)
{
    if (message.kind == MessageKind::File)
        return message.attachment.name;
    // The others have no names of their own.
    const QString usual = message.kind == MessageKind::Voice   ? u"aac"_s
                          : message.kind == MessageKind::Video ? u"mp4"_s
                          : message.kind == MessageKind::Gif   ? u"gif"_s
                                                               : u"jpg"_s;
    const QString ending = QFileInfo(QUrl(message.attachment.url).fileName()).suffix();
    return QDateTime::fromMSecsSinceEpoch(message.timestamp).toString(u"'Zalo' yyyy-MM-dd HH-mm-ss"_s) + u'.'
        + (ending.size() > 2 && ending.size() < 5 ? ending : usual);
}

void MessageModel::save(const MessageRow &message, Purpose purpose)
{
    const QString &url = message.attachment.url;
    if (!m_core || url.isEmpty())
        return;
    const quint64 request = m_core->saveFile(m_account, url, Preferences::instance().folder("downloads"), nameFor(message));
    m_actions.insert(request, Saving);
    m_saving.insert(request, {url, purpose});
}

QString MessageModel::savedPath(const MessageRow &message) const
{
    if (const QString path = m_saved.value(message.attachment.url); QFileInfo(path).isFile())
        return path;
    // It may have been on another day.
    const QString name = message.attachment.name;
    if (message.kind != MessageKind::File || message.attachment.size == 0 || name != QFileInfo(name).fileName())
        return {};
    const QFileInfo file(QDir(Preferences::instance().folder("downloads")).filePath(name));
    return file.isFile() && quint64(file.size()) == message.attachment.size ? file.filePath() : QString();
}

void MessageModel::fetchFor(qint64 localId, Purpose purpose)
{
    const MessageRow *row = find(localId);
    if (!row)
        return;
    if (const QString path = savedPath(*row); !path.isEmpty())
        use(path, purpose);
    else
        save(*row, purpose);
}

static std::function<void(const QString &)> &folderOpener()
{
    static std::function<void(const QString &)> opener;
    return opener;
}

void MessageModel::setFolderOpener(std::function<void(const QString &)> opener)
{
    folderOpener() = std::move(opener);
}

void MessageModel::kept(const QString &address, const QString &path, Purpose purpose)
{
    m_saved[address] = path;
    for (int n = 0; n < m_rows.size(); ++n) {
        if (m_rows[n].attachment.url == address)
            emit dataChanged(index(n), index(n), {SavedRole});
    }
    use(path, purpose);
}

void MessageModel::use(const QString &path, Purpose purpose)
{
    if (purpose == Keeping)
        return emit fileSaved(path);
    if (purpose == Opening)
        return openFile(path);
    if (folderOpener())
        return folderOpener()(path);
#if defined(Q_OS_WIN)
    // It wants the quotes in the middle.
    QProcess explorer;
    explorer.setProgram(qEnvironmentVariable("WINDIR") + u"\\explorer.exe"_s);
    explorer.setNativeArguments(u"/select,\""_s + QDir::toNativeSeparators(path) + u'"');
    explorer.startDetached();
#elif defined(Q_OS_MACOS)
    QProcess::startDetached(u"/usr/bin/open"_s, {u"-R"_s, path});
#else
    QDesktopServices::openUrl(QUrl::fromLocalFile(QFileInfo(path).path()));
#endif
}

// In the middle of the conversation, and not among what somebody wrote.
static bool standsAlone(const MessageRow &message)
{
    return message.kind == MessageKind::Reminder || message.kind == MessageKind::Poll || message.kind == MessageKind::Notice || message.kind == MessageKind::Drawn;
}

QHash<qint64, MessageModel::Place> MessageModel::placesIn(const QList<Shown> &newestFirst)
{
    const auto dayOf = [](const MessageRow &message) {
        return QDateTime::fromMSecsSinceEpoch(message.timestamp).date();
    };
    const auto together = [&](qsizetype older, qsizetype newer) {
        if (older >= newestFirst.size() || newer < 0)
            return false;
        const MessageRow &a = newestFirst[older];
        const MessageRow &b = newestFirst[newer];
        const bool alike = standsAlone(a) ? standsAlone(b) : !standsAlone(b) && a.outgoing == b.outgoing && a.senderId == b.senderId;
        return alike && b.timestamp - a.timestamp < GroupGapMs && dayOf(a) == dayOf(b);
    };
    QHash<qint64, Place> places;
    places.reserve(newestFirst.size());
    for (qsizetype row = 0; row < newestFirst.size(); ++row) {
        const bool newDay = row + 1 >= newestFirst.size() || dayOf(newestFirst[row + 1]) != dayOf(newestFirst[row]);
        places.insert(newestFirst[row].localId, {.first = !together(row + 1, row), .last = !together(row, row - 1), .newDay = newDay});
    }
    return places;
}

qint64 MessageModel::idAt(int row) const
{
    return row >= 0 && row < m_rows.size() ? m_rows[row].localId : 0;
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
    case RemovedRole:
        return row->removed;
    case RevealedRole:
        return isRevealed(*row);
    case RevealableRole:
        return row->recalled && !row->removed && hasContent(*row) && m_recalledStyle != u"show";
    case SenderNameRole:
        return row->senderName;
    case SenderIdRole:
        return row->senderId;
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
        return row->kind == MessageKind::Voice ? words(u"content.voice"_s) : row->kind == MessageKind::Call ? callTitle(row->body) : row->attachment.name;
    case DetailRole:
        switch (row->kind) {
        case MessageKind::File:
            return fileDetail(row->attachment.name, row->attachment.size);
        case MessageKind::Voice:
        case MessageKind::Video:
            return row->attachment.durationMs ? durationText(row->attachment.durationMs) : QString();
        case MessageKind::Link:
            return QUrl(row->attachment.url).host();
        case MessageKind::Contact:
            return words(u"content.contact"_s);
        case MessageKind::Location:
            return words(u"content.location"_s);
        case MessageKind::Call:
            return callDetail(row->body, row->attachment.durationMs);
        default:
            return QString();
        }
    case UrlRole:
        return row->attachment.url;
    case MomentRole:
        if (row->kind == MessageKind::Call)
            return QVariantMap{{u"video"_s, row->body.contains(u" video "_s)}, {u"missed"_s, row->body.endsWith(u" missed"_s)}};
        return row->kind == MessageKind::Reminder ? momentParts(qint64(row->attachment.size)) : QVariantMap();
    case PollRole:
        return row->kind == MessageKind::Poll ? QString::number(row->attachment.size) : QString();
    case VoiceWordsRole:
        return row->kind == MessageKind::Voice ? row->body : QString();
    case BankCardRole: {
        const auto card = m_bankCards.constFind(row->attachment.url);
        return row->kind == MessageKind::BankCard && card != m_bankCards.constEnd() ? QVariant(*card) : QVariant();
    }
    case FaceRole:
        return row->kind == MessageKind::Contact || row->kind == MessageKind::Link ? PictureProvider::source(m_account, row->attachment.thumb) : QString();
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
        return row->quote.isAny() ? contentText(row->quote.kind, row->quote.text).simplified() : QString();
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
    case ForwardableRole: {
        static const QList<MessageKind> kinds{MessageKind::Text, MessageKind::Photo, MessageKind::Sticker, MessageKind::File,
                                              MessageKind::Voice, MessageKind::Video, MessageKind::Link, MessageKind::Contact, MessageKind::Gif};
        return row->onServer && !row->recalled && kinds.contains(row->kind);
    }
    case TranslatedRole:
        return row->recalled ? QString() : m_translated.value(row->localId);
    case TranslatableRole:
        return isTranslatable(*row)
            && (m_translated.contains(row->localId)
                || (std::ranges::any_of(row->body, [](QChar c) { return c.isLetter(); })
                    && !readsLike(Language::instance().code(), row->body)));
    case SeenByRole:
        return row->seenBy;
    case ReachedRole:
        return int(row->reached);
    case SavedRole:
        return row->kind == MessageKind::File && !savedPath(*row).isEmpty();
    case StyledRole:
        return row->recalled || row->kind != MessageKind::Text
                   ? QString()
                   : styledText(row->body, row->mentions, row->styles);
    case FirstInGroupRole:
        return placeOf(*row).first;
    case LastInGroupRole:
        return placeOf(*row).last;
    case DayRole:
        return placeOf(*row).newDay ? dayText(row->timestamp, QDateTime::currentDateTime()) : QString();
    }
    return {};
}

QHash<int, QByteArray> MessageModel::roleNames() const
{
    // `messageState`, because `state` is already a property of every QML item.
    return {{LocalIdRole, "localId"},   {BodyRole, "body"},         {SenderNameRole, "senderName"},
            {SenderAvatarRole, "senderAvatar"}, {SenderIdRole, "senderId"},
            {TimestampRole, "timestamp"}, {TimeRole, "time"},       {OutgoingRole, "outgoing"},
            {StateRole, "messageState"}, {SupportedRole, "supported"},
            {FirstInGroupRole, "firstInGroup"}, {LastInGroupRole, "lastInGroup"}, {DayRole, "day"},
            {RecalledRole, "recalled"}, {RemovedRole, "removed"}, {RevealedRole, "revealed"}, {RevealableRole, "revealable"},
            {KindRole, "kind"},         {NameRole, "attachmentName"}, {DetailRole, "attachmentDetail"},
            {UrlRole, "url"},           {FaceRole, "face"},           {MomentRole, "moment"},      {BankCardRole, "bankCard"}, {PollRole, "poll"}, {VoiceWordsRole, "voiceWords"},           {QuoteNameRole, "quoteName"}, {QuoteTextRole, "quoteText"},
            {PicturesRole, "pictures"},   {ReactionsRole, "reactions"}, {ProgressRole, "progress"}, {OnServerRole, "onServer"}, {AnswerableRole, "answerable"}, {ForwardableRole, "forwardable"},
            {ReachedRole, "reached"},   {StyledRole, "styled"}, {SavedRole, "saved"}, {SeenByRole, "seenBy"}, {TranslatedRole, "translated"}, {TranslatableRole, "translatable"}};
}

void MessageModel::copyWords(const QString &words)
{
    QGuiApplication::clipboard()->setText(words);
}

QString MessageModel::doubtAbout(const QString &url)
{
    switch (::doubtAbout(url)) {
    case LinkDoubt::Disguised:
        return u"disguised"_s;
    case LinkDoubt::Letters:
        return u"letters"_s;
    case LinkDoubt::Numbers:
        return u"numbers"_s;
    case LinkDoubt::Program:
        return u"program"_s;
    case LinkDoubt::None:
        break;
    }
    return {};
}

QString MessageModel::serverOf(const QString &url)
{
    return ::serverOf(url);
}

QVariantMap MessageModel::accountCard(const QString &bin, const QString &number)
{
    return {{u"bank"_s, bankName(bin)}, {u"number"_s, number}, {u"holder"_s, QString()}, {u"code"_s, pictureOf(CoreClient::accountCode(bin, number))}};
}

void MessageModel::loadBankCard(const QString &url)
{
    const auto known = m_bankCards.constFind(url);
    if (!m_core || (known != m_bankCards.constEnd() && !known->isEmpty()) || m_bankCardRequests.values().contains(url))
        return;
    m_bankCardRequests.insert(m_core->loadBankCard(m_account, url), url);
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
