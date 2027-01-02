#pragma once

#include "CoreClient.h"
#include "RowModel.h"

#include <QDeadlineTimer>
#include <QElapsedTimer>
#include <QHash>
#include <QPointer>
#include <QSet>
#include <QTimer>
#include <QUrl>
#include <QtQmlIntegration/qqmlintegration.h>

#include <functional>

// The loaded part of one conversation, newest first: row 0 is the bottom of the screen.
class MessageModel : public RowModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    Q_PROPERTY(QString account READ account WRITE setAccount NOTIFY accountChanged)
    Q_PROPERTY(QString conversationKey READ conversationKey WRITE setConversationKey NOTIFY conversationKeyChanged)
    // Whether someone is looking at the conversation, so that what arrives counts as read.
    Q_PROPERTY(bool reading READ reading WRITE setReading NOTIFY readingChanged)
    // Whether the other side is writing right now.
    Q_PROPERTY(bool typing READ typing NOTIFY typingChanged)
    // The names of those who are writing, the first one first. One that is not known yet is empty.
    Q_PROPERTY(QStringList writers READ writers NOTIFY typingChanged)
    // Whether only the devices of both people can read what is written here.
    Q_PROPERTY(bool encrypted READ encrypted NOTIFY encryptedChanged)
    // The keys of the other person are not what they were, and nobody has said yet that it is fine.
    Q_PROPERTY(bool doubted READ doubted NOTIFY encryptedChanged)
    // Sixty digits, or empty until `loadSafetyCode` has brought them.
    Q_PROPERTY(QString safetyCode READ safetyCode NOTIFY safetyCodeChanged)
    // Whether others learn what we have seen, and when we are writing. What we learn of them does not
    // depend on it.
    Q_PROPERTY(bool tellSeen MEMBER m_tellSeen NOTIFY sharingChanged)
    Q_PROPERTY(bool tellTyping MEMBER m_tellTyping NOTIFY sharingChanged)
    // "ask", "show" or "hide": see Preferences.
    Q_PROPERTY(QString recalledStyle READ recalledStyle WRITE setRecalledStyle NOTIFY recalledStyleChanged)
    // Whether a line stands for what was removed here. Otherwise it is left out.
    Q_PROPERTY(bool showRemoved READ showRemoved WRITE setShowRemoved NOTIFY recalledStyleChanged)
    // How much space pictures take on this machine, in words. Empty until measured.
    Q_PROPERTY(QString pictureSpace READ pictureSpace NOTIFY pictureSpaceChanged)
    // Everyone in the open group: `id`, `name` and `avatar`. Loaded when first asked for.
    Q_PROPERTY(QVariantList members READ members NOTIFY membersChanged)
    // Whether an answer is still on its way. When it turns false, the view may need more rows.
    Q_PROPERTY(bool loading READ loading NOTIFY loadingChanged)
    // Whether there is something here that could be translated at once, or that has been.
    Q_PROPERTY(Batch batch READ batch NOTIFY batchChanged)

public:
    enum Role { LocalIdRole = Qt::UserRole, BodyRole, SenderNameRole, SenderIdRole, SenderAvatarRole, TimestampRole, TimeRole,
                OutgoingRole, StateRole, SupportedRole, FirstInGroupRole, LastInGroupRole, DayRole,
                RecalledRole, RemovedRole, RevealedRole, RevealableRole, KindRole, NameRole, DetailRole, UrlRole, FaceRole, MomentRole, BankCardRole, PollRole, VoiceWordsRole,
                QuoteNameRole, QuoteTextRole, PicturesRole, ReactionsRole, ProgressRole, OnServerRole, AnswerableRole, ForwardableRole,
                ReachedRole, StyledRole, SavedRole, SeenByRole, TranslatedRole, TranslatableRole, PassingRole };
    // The same order as MessageKind.
    enum Kind { Text, Unsupported, Photo, Sticker, File, Voice, Video, Gif, Link, Notice, Contact, Location, Reminder, BankCard, Drawn, Poll, Call };
    Q_ENUM(Kind)
    enum Action { Reacting, Recalling, Hiding, Saving, SendingFiles, Forwarding, SendingContact, Finding, Encrypting, Translating, TranslatingAll, Copying };
    Q_ENUM(Action)

    explicit MessageModel(CoreClient *core = nullptr, QObject *parent = nullptr);

    CoreClient *core() const { return m_core; }
    QString account() const { return m_account; }
    void setAccount(const QString &account);
    QString conversationKey() const { return m_conversationKey; }
    void setConversationKey(const QString &key);

    bool encrypted() const { return m_encrypted; }
    bool doubted() const { return m_doubted; }
    QString safetyCode() const { return m_safetyCode; }
    Q_INVOKABLE void loadSafetyCode();
    Q_INVOKABLE void trust();
    Q_INVOKABLE void encrypt();

    bool reading() const { return m_reading; }
    void setReading(bool reading);

    // Spaces around the text are dropped, and nothing is sent if nothing is left.
    // `replyTo` is the message that is answered, or 0. `people` are entries of `members` whose names stand in
    // the text after an @. `styles` are from Formatter.
    // At `due` in ms, or at once if that is 0.
    Q_INVOKABLE void send(const QString &text, qint64 replyTo = 0, const QVariantList &people = {}, const QVariantList &styles = {}, qint64 due = 0,
                          const QVariantMap &page = {});
    void sendSticker(const StickerRef &sticker);
    void sendGif(const GifRef &gif);
    Q_INVOKABLE void sendFiles(const QStringList &paths, const QString &words);
    // Files to choose from, by address: `path`, `name`, `detail`, `picture` and `source`. What is not a file
    // on this machine is left out.
    Q_INVOKABLE QVariantList describeFiles(const QList<QUrl> &urls) const;
    // The files that were copied somewhere, or a picture that was copied, as a file.
    Q_INVOKABLE static QList<QUrl> copiedFiles();
    // Makes a file of a picture, for sending it. Empty if it cannot be written.
    static QUrl keepPicture(const QImage &image);
    Q_INVOKABLE void stopSending(qint64 localId);
    Q_INVOKABLE void retry(qint64 localId);
    // Adds our reaction with this icon, or takes back all of ours if it is one of them.
    Q_INVOKABLE void react(qint64 localId, const QString &icon);
    // Those of these messages that we can take back as they are now.
    Q_INVOKABLE QVariantList recallable(const QVariantList &localIds) const;
    // These four take one or several messages, whatever their order.
    Q_INVOKABLE void recall(const QVariantList &localIds);
    Q_INVOKABLE void hide(const QVariantList &localIds);
    // Those that have RemovedRole.
    Q_INVOKABLE void bringBack(const QVariantList &localIds);
    // Sends what they say to all of these conversations.
    Q_INVOKABLE void forward(const QVariantList &localIds, const QStringList &conversationKeys);
    // The same with a part of what a message says, as a text of our own.
    Q_INVOKABLE void forwardWords(const QString &words, const QStringList &conversationKeys);
    // Sends the contact cards of these people into the open conversation.
    Q_INVOKABLE void sendContacts(const QStringList &personKeys);
    // Fills `TranslatedRole` with the text in the language of the interface, or empties it again. Nothing is kept.
    // With a `part`, that is translated instead of the whole.
    Q_INVOKABLE void translate(qint64 localId, const QString &part = {});
    enum Batch { NothingForeign, Offered, Running, Translated };
    Q_ENUM(Batch)
    Batch batch() const { return m_batch; }
    // What others wrote in another language: first what is on the screen, then the rest of what is loaded, each from the newest
    // on. While it goes on, this only puts what is on the screen now before the rest.
    Q_INVOKABLE void translateAll(const QVariantList &onScreen);
    Q_INVOKABLE void stopTranslating();
    Q_INVOKABLE void hideTranslations();
    // With the names, if they are from several people.
    Q_INVOKABLE void copy(const QVariantList &localIds) const;
    // All pictures that are loaded, oldest first: `localId` and `source`.
    Q_INVOKABLE QVariantList allPictures() const;
    // `url` and `name` of a file that can be looked at here, or nothing.
    Q_INVOKABLE QVariantMap readable(qint64 localId) const;
    static QVariantMap readableOf(const MessageRow &message);
    Q_INVOKABLE void copyWords(const QString &words);
    // Has `BankCardRole` filled.
    Q_INVOKABLE void loadBankCard(const QString &url);
    // What speaks against opening an address, as the end of a key below link.doubt, or empty.
    Q_INVOKABLE static QString doubtAbout(const QString &url);
    // Of the server that an address leads to.
    Q_INVOKABLE static QString serverOf(const QString &url);
    // What a BankCard shows about an account that was found in a text.
    Q_INVOKABLE static QVariantMap accountCard(const QString &bin, const QString &number);
    // Saves the picture or file of a message where downloads go.
    Q_INVOKABLE void saveFile(qint64 localId);
    // Puts a picture into the clipboard, in its full size.
    Q_INVOKABLE void copyPicture(qint64 localId);
    // The same with one as the interface shows it, turned clockwise by so many quarters.
    Q_INVOKABLE void copyShown(const QString &source, int turns = 0);
    // Those that are not saved yet are saved before.
    Q_INVOKABLE void openSaved(qint64 localId) { fetchFor(localId, Opening); }
    Q_INVOKABLE void showInFolder(qint64 localId) { fetchFor(localId, Showing); }
    // For tests: is called instead of showing a folder.
    static void setFolderOpener(std::function<void(const QString &)> opener);
    // One that is in no message, by its source.
    Q_INVOKABLE void savePicture(const QString &source);
    // The same for a message that may not be loaded.
    void saveFileOf(const MessageRow &message);
    // With whatever the system uses for it. Programs are only shown in their folder.
    Q_INVOKABLE static void openFile(const QString &path);
    // What an answer to this message shows of it: `localId`, `name` and `text`.
    Q_INVOKABLE QVariantMap quoted(qint64 localId) const;

    // Names the open conversation among those of all accounts. Empty if none is open.
    Q_PROPERTY(QString draftName READ draftName NOTIFY conversationKeyChanged)
    QString draftName() const;
    // Unfinished text, kept until the application ends.
    Q_INVOKABLE QString draft(const QString &name) const { return m_drafts.value(name); }
    Q_INVOKABLE void keepDraft(const QString &name, const QString &text);
    Q_INVOKABLE static QString joined(const QString &returned, const QString &typed);
    // Shows what a recalled message said, or hides it again.
    Q_INVOKABLE void reveal(qint64 localId, bool shown);

    bool typing() const { return !m_writers.isEmpty(); }
    QStringList writers() const;
    QVariantList members() const { return m_members; }
    Q_INVOKABLE void loadMembers();
    // As `id`, `name` and `avatar`. Names are empty as long as the members are not known.
    Q_INVOKABLE QVariantList seenBy(const QStringList &ids) const;
    // To be called whenever the person writes. Tells the others now and then.
    Q_INVOKABLE void wrote();
    bool loading() const { return m_loading != 0; }
    // Both are ignored while loading, and once the respective end has been reached.
    Q_INVOKABLE void loadOlder();
    Q_INVOKABLE void loadNewer();
    // Opens a conversation at one of its messages.
    Q_INVOKABLE void openAt(const QString &key, qint64 localId);
    // Goes to what this message answers, or to what is pinned.
    Q_INVOKABLE void openQuoted(qint64 localId);
    void openOriginal(const Quote &quote);
    QString recalledStyle() const { return m_recalledStyle; }
    bool showRemoved() const { return m_showRemoved; }
    void setShowRemoved(bool show);
    void setRecalledStyle(const QString &style);
    QString pictureSpace() const { return m_pictureSpace; }
    Q_INVOKABLE void measurePictures();
    Q_INVOKABLE void clearPictures();
    // Goes back to the newest rows, however far away they are. False if they are already here.
    Q_INVOKABLE bool showNewest();

    // -1 if the message is not here.
    Q_INVOKABLE int rowOf(qint64 localId) const;
    // 0 if there is no such row.
    Q_INVOKABLE qint64 idAt(int row) const;

    // Takes rows oldest first, as the engine delivers them.
    void setRows(const QList<MessageRow> &oldestFirst);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

signals:
    void accountChanged();
    void conversationKeyChanged();
    void readingChanged();
    void loadingChanged();
    void typingChanged();
    void encryptedChanged();
    void safetyCodeChanged();
    void sharingChanged();
    void membersChanged();
    void recalledStyleChanged();
    void pictureSpaceChanged();
    void batchChanged();
    // The message that openAt was asked for is here.
    void arrived(qint64 localId);
    // The text did not even get into the conversation. It has been put before the draft of the
    // conversation it belongs to; whoever shows that draft has to add it.
    void sendFailed(const QString &conversation, const QString &text);
    void actionFailed(MessageModel::Action action);
    void forwarded();
    void fileSaved(const QString &path);
    // Around every update of the rows, for a view that has to stay at the newest message.
    void aboutToUpdate();
    void updated();

private:
    // A message, or several pictures that were sent together and look like one.
    struct Shown : MessageRow
    {
        QList<MessageRow> album; // all of them, oldest first, or empty
        bool operator==(const Shown &) const = default;
    };
    QList<Shown> joined(const QList<MessageRow> &oldestFirst) const;
    QVariantMap picture(const MessageRow &row) const;
    void open();
    enum Purpose { Keeping, Opening, Showing };
    void fetchFor(qint64 localId, Purpose purpose);
    void save(const MessageRow &message, Purpose purpose);
    void kept(const QString &address, const QString &path, Purpose purpose);
    void use(const QString &path, Purpose purpose);
    static QString nameFor(const MessageRow &message);
    // Where the file of the message was saved, or empty.
    QString savedPath(const MessageRow &message) const;
    // Also finds a picture that is part of an album.
    const MessageRow *find(qint64 localId) const;
    bool isRevealed(const MessageRow &row) const;
    void showAnew();
    QString textOf(const MessageRow &row) const;
    void markRead();
    // How a row looks because of its neighbours.
    struct Place
    {
        bool first = true; // of several messages in a row by the same person
        bool last = true;
        bool newDay = true;
        bool operator==(const Place &) const = default;
    };
    static QHash<qint64, Place> placesIn(const QList<Shown> &newestFirst);
    Place placeOf(const MessageRow &row) const { return m_places.value(row.localId); }
    void setLoading(quint64 request);

    QPointer<CoreClient> m_core;
    QList<Shown> m_rows;
    QString m_account;
    QString m_conversationKey;
    QHash<qint64, Place> m_places;
    struct Sending
    {
        QString conversation;
        QString text;
    };
    QHash<quint64, Sending> m_sending;
    QHash<quint64, Action> m_actions;
    QHash<quint64, int> m_copyTurns;
    QHash<quint64, std::pair<QString, Purpose>> m_saving; // the address
    QHash<QString, QString> m_saved; // from the address to the path
    QString m_soughtIn; // the conversation in which an original is looked for
    // Those that were asked for, by address. Empty ones could not be read.
    QHash<QString, QVariantMap> m_bankCards;
    QHash<quint64, QString> m_bankCardRequests;
    QHash<qint64, QString> m_translated;
    QHash<quint64, qint64> m_translations;
    // Of one time that many are translated. Each is a question to the service, which allows only so many.
    static constexpr int MostAtOnce = 50;
    static constexpr int TogetherAtMost = 3;
    Batch m_batch = NothingForeign;
    int m_batchLeft = 0;
    bool m_batchFailed = false;
    QList<qint64> m_batchQueue;
    QSet<quint64> m_batchRequests; // of those in m_translations
    QSet<qint64> m_untranslatable;
    // What is loaded, and whether it is foreign to `m_foreignTo`. Looking at every word each time would cost half a frame.
    QHash<QString, bool> m_foreign;
    QString m_foreignTo;
    QHash<QString, QString> m_drafts;
    QSet<qint64> m_revealed;
    void lookWhetherEncrypted();
    void showTranslation(qint64 localId, const QString &text);
    bool isTranslatable(const MessageRow &row) const;
    QList<qint64> foreignRows();
    void goOnTranslating();
    void lookForForeign();
    QList<qint64> oldestFirst(const QVariantList &localIds) const;
    bool m_encrypted = false;
    bool m_doubted = false;
    QString m_safetyCode;
    quint64 m_codeRequest = 0;
    bool m_reading = false;
    bool m_tellSeen = true;
    QString m_recalledStyle = QStringLiteral("ask");
    bool m_showRemoved = false;
    QString m_pictureSpace;
    quint64 m_measuring = 0;
    quint64 m_clearing = 0;
    qint64 m_sought = 0;
    bool m_tellTyping = true;
    // The next one of them who may have stopped.
    QTimer m_typing;
    struct Writer
    {
        QString id;
        QDeadlineTimer until;
    };
    QList<Writer> m_writers;
    void forgetWriters(const std::function<bool(const Writer &)> &which);
    QElapsedTimer m_toldTyping;
    QVariantList m_members;
    quint64 m_membersRequest = 0;
    quint64 m_loading = 0;
    enum class Direction { None, Older, Newer };
    Direction m_direction = Direction::None;
    bool m_changedWhileLoading = false;
    bool m_atOldest = false;
    bool m_atNewest = true;
    bool m_reopened = false;
};
