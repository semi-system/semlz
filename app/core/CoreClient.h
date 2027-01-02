#pragma once

#include <QByteArray>
#include <QImage>
#include <QList>
#include <QObject>
#include <QRectF>
#include <QVariantMap>

#include <memory>

struct AccountRow
{
    enum Status { Connecting, Online, Offline, Expired, Unavailable };

    QString id;
    QString person; // by what others know them, or empty
    QString name;
    QString avatar; // the address of a picture, or empty
    Status status = Connecting;
    quint32 unread = 0;
    bool complete = false; // whether no conversation is missing because it is still on its way

    bool operator==(const AccountRow &) const = default;
};

struct LoginStatus
{
    enum Step { Gone, Requesting, WaitingScan, WaitingConfirm, Authorized, Expired, Limited, Refused, Failed, Letters, Code, NewPassword };

    Step step = Gone;
    QByteArray png; // the code or the letters, or whoever has scanned the code
    qint64 expiresAt = 0;
    QString name;
    quint32 retryAfter = 0; // seconds
    qint64 code = 0;        // the server's when refused, also a code or a new password; the engine's when failed
    QString account;        // who signed in, once authorized
    bool again = false;     // the code has changed and has to be scanned once more, or the letters were wrong
};

// The same order as in the engine's MessageKind.
enum class MessageKind { Text, Unsupported, Photo, Sticker, File, Voice, Video, Gif, Link, Notice, Contact, Location, Reminder, BankCard, Drawn, Poll, Call };

struct ConversationRow
{
    QString key;
    QString title;
    QString avatar; // the address of a picture, or empty
    QString preview;
    bool previewOutgoing = false;
    QString previewSender;
    bool previewRecalled = false;
    MessageKind previewKind = MessageKind::Text;
    qint64 timestamp = 0;
    quint32 unread = 0;
    bool marked = false; // as unread, by hand
    bool aside = false; // in the box for those that matter less
    bool pinned = false;
    qint64 mutedUntil = 0; // no notifications until then
    qint64 label = 0;      // the id of its label, or 0
    bool hidden = false;   // only for someone who knows the digits
    qint64 lifetime = 0;   // how long new messages stay, in ms, or 0 for ever

    bool operator==(const ConversationRow &) const = default;
};

struct VoiceState
{
    QString url; // of what was played last, or empty
    bool playing = false;
    quint32 position = 0; // in ms, like the next
    quint32 duration = 0;
};

// The same steps as in CallController. None if there is no call.
struct CallPartner
{
    quint32 id = 0; // tells them from the others in this call
    QString person; // empty if nobody knows them
    bool silent = false;
    QSize sight; // of their picture, or empty if there is none

    bool operator==(const CallPartner &) const = default;
};

struct CallRow
{
    quint64 number = 0; // tells it from the others
    QString account;
    QString person; // the other side, or whoever calls a group
    bool inGroup = false;
    QString group; // empty if nobody knows which one
    QList<CallPartner> others; // who takes part in the call of a group beside us
    bool couldNotAdd = false; // The last ones who were asked were not let in.
    bool incoming = false;
    bool video = false; // Whoever calls wants to be seen as well.
    QSize sight; // of the picture of the other side, or empty if there is none
    int showing = 0; // whether they see us, in the order of the core
    bool showsScreen = false; // It is a screen, and not we ourselves.
    QSize ownSight; // of our own picture, or empty if there is none
    qint64 tapeSeconds = -1; // for how long it has been kept in a file, or -1 if it is not
    QString tapeFile; // the last one that is whole
    bool tapeFailed = false;
    int step = 0;
    qint64 talked = 0; // in ms
    bool muted = false;
    bool held = false; // Neither side hears or sees the other for now.
    bool deaf = false; // Nobody hears us, because there is no microphone.
    bool silentThere = false; // The other side has turned its microphone off.
    bool weak = false;
    int level = 0; // from 0 to 255

    bool operator==(const CallRow &) const = default;
};

// What is behind a link. Without a title if there is nothing.
struct LinkPage
{
    QString url;
    QString title;
    QString description;
    QString site;
    QString picture;
};

// Somebody wants us to be in a group. Whether we have said yes and wait for someone there to agree.
struct Invitation
{
    QString group;
    QString name;
    QString avatar;
    QString by;
    bool waits = false;
};

// A prepared text, and the word that finds it.
struct QuickMessage
{
    qint64 id = 0;
    QString keyword;
    QString text;
};

struct Person
{
    QString id; // empty if there is nobody
    QString name;
    QString ownName;
    QString avatar;
    QString largeAvatar; // or empty
    QString about;
    QString birthday;
    enum Gender { Unknown, Male, Female } gender = Unknown;
    QString cover;
    QString phone;
    QStringList groups; // the ids of those that both of us are in
    bool isFriend = false;
    bool isBlocked = false;
    bool isOfficial = false; // and not a person
    QString words; // said with a request
    bool received = false; // Of a request: by them, or else by us.
    QString suggestion; // If the service has only suggested them: the words for Dismiss.
};

// A microphone, loudspeaker or camera that is plugged in.
struct DeviceRow
{
    enum Sort { Microphone, Loudspeaker, Camera };
    Sort sort;
    QString id;
    QString name;
};

struct NewVersion
{
    QString version; // empty if there is nothing newer
    QString page;
};

// How far the transfer from the phone has got.
struct HistoryState
{
    enum Step { Idle, Calling, Asking, Receiving } step = Idle;
    int done = 0; // conversations
    int all = 0;
    int messages = 0;
};

struct PollOption
{
    qint64 id = 0;
    QString text;
    int votes = 0;
    bool ours = false;
    QStringList voters; // the ids of the others
};

struct PollRules
{
    bool several = false;    // More than one answer can be chosen.
    bool extendable = false; // Everyone can add answers.
    bool anonymous = false;  // Nobody learns who chose what.
    bool hidden = false;     // The result is only shown to those who have chosen.
    qint64 closes = 0;       // 0 if it stays open.
};

struct PollState
{
    qint64 id = 0; // 0 if there is none
    QString question;
    QList<PollOption> options;
    int voters = 0;
    PollRules rules;
    bool closed = false;
    bool ours = false;
    qint64 created = 0;
};

// A poll, or else a note.
struct BoardEntry
{
    PollState poll;
    QString note;
    QString text;
    QString creator;
    bool ours = false;
    qint64 created = 0;
};

struct GroupMember
{
    QString id;
    QString name;
    QString avatar;
    int role = 2; // As in Group.
};

struct Group
{
    enum Role { Owner, Deputy, Member };
    QString id; // empty if there is none
    QString name;
    QString avatar;
    QString about;
    QList<GroupMember> members;
    int total = 0;
    int role = Member;
    QList<bool> settings; // in the order of GroupSetting in the engine
    QString link;
    QList<GroupMember> waiting;
    QList<GroupMember> blocked;
};

struct FilmState
{
    bool playing = false;
    bool waiting = false; // for what comes next to arrive
    quint32 position = 0; // in ms, like the next
    quint32 duration = 0;
    QSize size; // after turning, or empty if there is no such film
    int turns = 0; // clockwise, in quarters
};

struct RecorderState
{
    bool recording = false;
    quint32 duration = 0; // in ms
    quint8 level = 0; // the loudest since the last time somebody asked
    bool full = false; // Nothing more is taken in.
};

struct ReminderRow
{
    QString id;
    QString title;
    qint64 start = 0;
    int repeat = 0; // never, daily, weekly, monthly
    bool ours = false;
    int yes = 0; // how many of a group come
    int no = 0;
    int answer = 0; // whether we come: not said, yes, no
};

struct LaterRow
{
    qint64 id = 0;
    qint64 due = 0; // in ms
    QString text;
    bool missed = false; // Its time has passed without a chance to send it.
};

struct BankCard
{
    QString bank; // empty if the card could not be read
    QString number;
    QString holder;
    QByteArray code; // a PNG, or empty
};

// What the service keeps about an account, for all of its devices.
struct AccountSettings
{
    bool known = false; // whether they could be had at all
    QVariantMap values; // by the names of the service
};

struct LabelRow
{
    qint64 id = 0;
    QString name;
    QString color; // as #rrggbb, or empty

    bool operator==(const LabelRow &) const = default;
};

struct ContactRow
{
    QString key;
    QString name;
    QString avatar;

    bool operator==(const ContactRow &) const = default;
};

// Whatever is not text. Fields that do not apply are empty or 0.
struct Attachment
{
    QString url;
    QString thumb;
    QString name;
    quint64 size = 0;
    quint32 width = 0;
    quint32 height = 0;
    quint32 durationMs = 0;
    QString album; // the same for pictures that were sent together
    quint32 albumPlace = 0;

    bool operator==(const Attachment &) const = default;
};

struct Quote
{
    // Either may be empty. Both are if nothing is quoted.
    QString serverId;
    QString clientId;
    MessageKind kind = MessageKind::Text;
    QString senderName;
    QString text;

    bool isAny() const { return !serverId.isEmpty() || !clientId.isEmpty(); }
    bool operator==(const Quote &) const = default;
};

// Something that is written in a picture. `place` is in parts of its width and height.
struct PictureWord
{
    QString text;
    int line = 0; // in the order in which one reads
    QRectF place;
};

struct PinRow
{
    QString id;
    bool isNote = false; // Neither is a message.
    bool isPoll = false;
    Quote message;
    QString creator;
    qint64 created = 0;

    bool operator==(const PinRow &) const = default;
};

struct Reaction
{
    QString icon; // the server's code
    quint32 count = 0;
    bool mine = false;

    bool operator==(const Reaction &) const = default;
};

// A name in the text that calls someone. Positions are those of QString.
// `look` as the service writes it, such as b,c_db342e.
struct Style
{
    quint32 start = 0;
    quint32 length = 0;
    QString look;

    bool operator==(const Style &) const = default;
};

struct Mention
{
    QString userId; // empty for everyone
    quint32 start = 0;
    quint32 length = 0;

    bool operator==(const Mention &) const = default;
};

struct MessageRow
{
    enum State { Sending, Sent, Failed, Uncertain };

    qint64 localId = 0;
    QString senderId;
    QString senderName;
    QString senderAvatar;
    QString body;
    qint64 timestamp = 0;
    bool outgoing = false;
    MessageKind kind = MessageKind::Text;
    State state = Sent;
    bool recalled = false; // then `body` is what it said, or empty if that is not known
    bool removed = false; // here, and can be brought back; then `recalled` is set as well
    bool passing = false; // goes away by itself
    bool onServer = true;    // so that others can find it
    bool answerable = true;
    enum Reached { Server, Device, Eyes };
    Reached reached = Server; // how far one of ours has got, in groups with anybody
    QStringList seenBy; // the ids of those who have, in groups
    QList<Mention> mentions;
    QList<Style> styles;
    Attachment attachment;
    Quote quote;
    QList<Reaction> reactions;

    bool operator==(const MessageRow &) const = default;
};

struct HitRow
{
    QString conversationKey;
    qint64 localId = 0;
    QString senderName;
    bool outgoing = false;
    MessageKind kind = MessageKind::Text;
    QString body;
    qint64 timestamp = 0;
};

struct StickerPack
{
    quint32 id = 0;
    QString name;
    QString icon; // the address of a picture, or empty
};

// A moving picture that the service offers. `preview` stands still.
struct GifRef
{
    QString url;
    QString preview;
    quint32 width = 0;
    quint32 height = 0;
};

struct GifTopic
{
    // In Vietnamese and English.
    QString name;
    QString english;
    QString words;
};

struct GifPage
{
    QList<GifRef> gifs;
    bool more = false;
};

struct StickerRef
{
    quint32 id = 0;
    quint32 category = 0;
    quint32 style = 0;
    QString url;
};

// The interface's view of the Rust engine. Lives on the GUI thread, and so do its signals.
// Commands return a request number that comes back in commandDone.
class CoreClient : public QObject
{
    Q_OBJECT
public:
    // These are null if the engine could not start. Only one engine may use a folder at a time.
    static std::unique_ptr<CoreClient> open(const QString &dataFolder);
    // Connects to a server inside this process. Only in builds with test hooks.
    static std::unique_ptr<CoreClient> fake(const QString &dataFolder);
    static std::unique_ptr<CoreClient> demo(int conversations, int messages);
    ~CoreClient() override;

    QList<AccountRow> accounts() const;
    bool keysInFile() const;
    // Into the log. Only where something went wrong in the interface, never what it showed.
    static void noteTrouble(const QString &what);

    // Both return a number for the login. `renew` is an account to sign in again, or empty.
    quint64 startLogin(const QString &renew);
    quint64 startPasswordLogin(const QString &phone, const QString &password, const QString &renew);
    // Sets a new password for whoever has this number, and signs in with it.
    quint64 startPasswordReset(const QString &phone, const QString &renew);
    LoginStatus login(quint64 id) const;
    // What somebody has read in the picture, or nothing for another one. Also a code or a new password, if that is asked for.
    void answerLogin(quint64 id, const QString &letters);
    void cancelLogin(quint64 id);

    quint64 signOut(const QString &account);
    quint64 deleteData(const QString &account);
    // Tries again to open an account that was unavailable.
    quint64 reopen(const QString &account);

    // Pinned ones first, then the newest.
    QList<ConversationRow> conversations(const QString &account) const;
    // Change together with the conversations.
    QList<LabelRow> labels(const QString &account) const;
    // Everyone the account can write to, sorted by name.
    QList<ContactRow> contacts(const QString &account) const;
    // Oldest first. A conversation key is "d:<id>" for a person and "g:<id>" for a group.
    QList<MessageRow> messageWindow(const QString &account, const QString &conversationKey) const;

    quint64 openConversation(const QString &account, const QString &conversationKey);
    // Like openConversation, but at a certain message.
    quint64 openAt(const QString &account, const QString &conversationKey, qint64 localId);
    // Messages with these words, in one conversation or, without a key, in all.
    quint64 search(const QString &account, const QString &words, const QString &within = {});
    QList<HitRow> takeHits(quint64 request);
    // How much space the pictures on this machine take, in bytes.
    // What was shared in a conversation, the newest first.
    enum class Shared { Pictures, Files, Links };
    quint64 loadShared(const QString &account, const QString &conversationKey, Shared what, int limit);
    QList<MessageRow> takeShared(quint64 request);
    quint64 measurePictures(const QString &account);
    quint64 takeSize(quint64 request);
    quint64 clearPictures(const QString &account);
    quint64 loadOlder(const QString &account, const QString &conversationKey);
    quint64 loadNewer(const QString &account, const QString &conversationKey);

    // `replyTo` is the local id of the message that is answered, or 0.
    // At `due` in ms, or at once if that is 0.
    quint64 sendText(const QString &account, const QString &conversationKey, const QString &text,
                     qint64 replyTo = 0, const QList<Mention> &mentions = {}, const QList<Style> &styles = {}, qint64 due = 0);
    // Asks the service, so that this computer does not connect to the page. Collected with takeLink.
    quint64 previewLink(const QString &account, const QString &link);
    LinkPage takeLink(quint64 request);
    quint64 sendLink(const QString &account, const QString &conversationKey, const QString &text,
                     const QList<Mention> &mentions, const LinkPage &page);
    // Files on this machine, all of them or none. Pictures among them are sent as pictures.
    quint64 sendFiles(const QString &account, const QString &conversationKey, const QStringList &paths,
                      const QString &words);
    // Between 0 and 1 while the file of a message is on its way, otherwise negative.
    double sendingProgress(const QString &account, qint64 localId) const;
    void cancelSending(const QString &account, qint64 localId);
    quint64 sendSticker(const QString &account, const QString &conversationKey, const StickerRef &sticker);
    // Collect the answer with the same request number. Works once.
    quint64 loadStickerPacks(const QString &account);
    QList<StickerPack> takeStickerPacks(quint64 request);
    quint64 loadRecentStickers(const QString &account);
    quint64 loadStickers(const QString &account, quint32 pack);
    quint64 searchStickers(const QString &account, const QString &words);
    // Those that fit what is being written. The service only hears of words that it has stickers for.
    quint64 suggestStickers(const QString &account, const QString &words);
    QList<StickerRef> takeStickers(quint64 request);
    // Into the language with this code.
    quint64 translate(const QString &account, qint64 localId, const QString &part, const QString &into);
    QString takeTranslation(quint64 request);
    // The popular ones without words. After the first `from`.
    quint64 loadGifs(const QString &account, const QString &words, quint32 from);
    GifPage takeGifs(quint64 request);
    // Names and words of what people look for, as GifTopic.
    quint64 loadGifTopics(const QString &account);
    QList<GifTopic> takeGifTopics(quint64 request);
    quint64 sendGif(const QString &account, const QString &conversationKey, const GifRef &gif);
    // An empty icon takes back all of our reactions to the message.
    quint64 react(const QString &account, qint64 localId, const QString &icon);
    quint64 recall(const QString &account, const QList<qint64> &localIds);
    quint64 hide(const QString &account, const QList<qint64> &localIds);
    // Takes that back on this computer.
    quint64 bringBack(const QString &account, const QList<qint64> &localIds);
    quint64 retrySend(const QString &account, qint64 localId);
    // `tell` lets the others know that we have seen their messages.
    quint64 markRead(const QString &account, const QString &conversationKey, bool tell = true);
    quint64 setHidden(const QString &account, const QString &conversationKey, bool hidden);
    // Four digits show what is hidden. `old` is empty if there were none.
    quint64 setHiddenPin(const QString &account, const QString &old, const QString &fresh);
    bool hasHiddenPin(const QString &account) const;
    bool opensHidden(const QString &account, const QString &digits) const;
    // New messages stay for so many ms, or for ever if 0.
    quint64 setLifetime(const QString &account, const QString &conversationKey, qint64 lifetime);
    // These two change the conversation on every device.
    quint64 setPinned(const QString &account, const QString &conversationKey, bool pinned);
    quint64 setMarked(const QString &account, const QString &conversationKey, bool marked);
    // Whether there is a box for conversations that matter less.
    bool hasTwoBoxes(const QString &account) const;
    // How much of the log is kept. Whichever of both is reached first counts.
    void limitLog(int days, int megabytes);
    quint64 setTwoBoxes(const QString &account, bool on);
    quint64 setAside(const QString &account, const QString &conversationKey, bool aside);
    // Removes its messages from this machine only.
    quint64 clearConversation(const QString &account, const QString &conversationKey);
    // A new one if `id` is 0. The colour is written as #rrggbb.
    quint64 saveLabel(const QString &account, qint64 id, const QString &name, const QString &color);
    quint64 removeLabel(const QString &account, qint64 id);
    // For so many seconds, for ever if negative, or no longer if 0.
    quint64 mute(const QString &account, const QString &conversationKey, qint64 seconds);
    // 0 is no label.
    quint64 setLabel(const QString &account, const QString &conversationKey, qint64 label);
    // Lets the others know that we are writing. Not to be called at every letter.
    quint64 tellTyping(const QString &account, const QString &conversationKey);
    // Done as soon as it has begun. `call` tells how it goes on, and `callChanged` when.
    quint64 startCall(const QString &account, const QString &person, bool shows);
    // Calls these people of a group.
    quint64 startGroupCall(const QString &account, const QString &group, const QStringList &people, bool shows);
    // How somebody there looks in a recording while they are not seen, and their name. Neither may be transparent.
    void dressPartner(quint32 partner, const QImage &card, const QImage &label);
    // Asks further people of the group into the call that goes on.
    void addToCall(const QStringList &people);
    // Of somebody in the call of a group.
    QImage takePartnerPicture(quint32 partner);
    CallRow call() const;
    // Everybody who waits for us to pick up, also while a call goes on.
    QList<CallRow> ringingCalls() const;
    // Picks up one of these. A call that goes on ends before that.
    void pickCall(quint64 number);
    void declineCall(quint64 number);
    // The picture of the other side to be seen now, or none if it is still the last one.
    QImage takeCallPicture();
    // The same of our own.
    QImage takeOwnPicture();
    // Switches our camera on or off. The first time, this fetches OpenH264 from Cisco.
    void showInCall(bool shows);
    // Shows a screen instead, counted from 0 and at this place in its own pixels.
    void showScreenInCall(int index, const QRect &place);
    // How much room the pictures of each account may take, or 0 for as much as there is.
    void limitPictures(int megabytes);
    // Whether pictures for this account are fetched as soon as they arrive.
    void fetchAhead(const QString &account, bool ahead);
    // Whether calls to this account ring here, or only on the phone.
    void takeCalls(const QString &account, bool taken);
    // Whether calls in groups ring here.
    void takeGroupCalls(bool taken);
    // What is plugged in. Collect the answer with the same request number.
    quint64 findDevices();
    QList<DeviceRow> takeDevices(quint64 request);
    // Uses this one from now on, or the one that the system prefers if it is empty or not there.
    void chooseDevice(DeviceRow::Sort sort, const QString &id);
    // Cisco wants that the person can switch it off.
    void allowOpenH264(bool allowed);
    // Keeps the call in this file, whose name still needs an ending, or ends that if it is empty.
    void tapeCall(const QString &base);
    void acceptCall();
    // Also gives up or declines.
    void hangUpCall();
    void muteCall(bool muted);
    void holdCall(bool held);
    // Forgets one that is over.
    void dismissCall();
    // All three are collected with takeQuickMessages. A new one if `id` is 0.
    quint64 loadQuickMessages(const QString &account);
    quint64 saveQuickMessage(const QString &account, const QuickMessage &message);
    quint64 removeQuickMessage(const QString &account, qint64 id);
    QList<QuickMessage> takeQuickMessages(quint64 request);
    // Collect them with the same request number. Works once.
    quint64 loadAccountSettings(const QString &account);
    // Those codes of `commandDone` that somebody has to tell apart. The same as in the engine.
    static constexpr int TimeoutError = 3;
    static constexpr int RateLimitedError = 5;
    static constexpr int RejectedError = 6;
    static constexpr int NotFoundError = 7;
    static constexpr int WrongAccountError = 8;
    static constexpr int UnavailableError = 9;

    // Plays the recording at the address, from where it stands if it was the last one.
    quint64 playVoice(const QString &account, const QString &url);
    // How loud it is from beginning to end, from 0 to 255. Works once.
    QByteArray takePeaks(quint64 request);
    // To be asked for several times a second while something plays.
    VoiceState voiceState() const;
    void pauseVoice();
    void seekVoice(quint32 position);
    void stopVoice();
    // Turns a voice message into text, which becomes its body.
    quint64 readVoice(const QString &account, qint64 localId);
    // Looks for someone by their whole phone number. The answers of both are collected with takePerson.
    quint64 findPerson(const QString &account, const QString &phone);
    quint64 loadPerson(const QString &account, const QString &id);
    // Without groups and the large picture, which take more questions.
    quint64 loadProfile(const QString &account, const QString &id);
    // What others see of us. All of these are collected with takePerson too. The birthday is written like 01/02/1990.
    quint64 loadMe(const QString &account);
    quint64 changeWhoIAm(const QString &account, const QString &name, const QString &birthday, Person::Gender gender);
    quint64 changeAboutMe(const QString &account, const QString &words);
    quint64 changeMyPicture(const QString &account, const QByteArray &jpeg, int side);
    // Takes one again that we had before, or deletes it for good.
    quint64 useMyPicture(const QString &account, const QString &id);
    quint64 forgetMyPicture(const QString &account, const QString &id);
    Person takePerson(quint64 request);
    // Ids and addresses of those that others see or have seen, the present one first.
    quint64 loadMyPictures(const QString &account);
    QList<QPair<QString, QString>> takeMyPictures(quint64 request);
    // Those that we got, then those that we sent.
    // Friends whose messages we have refused. Collected with `takeMembers`.
    quint64 loadBlocked(const QString &account);
    // When friends were here last, by id and in ms.
    quint64 loadPresence(const QString &account);
    QHash<QString, qint64> takePresence(quint64 request);
    quint64 loadInvitations(const QString &account);
    QList<Invitation> takeInvitations(quint64 request);
    quint64 answerInvitation(const QString &account, const QString &group, bool yes);
    quint64 loadFriendRequests(const QString &account);
    QList<Person> takeFriendRequests(quint64 request);
    // The same as in the engine. `words` go with Ask, and are the name for Rename, where none takes it away.
    enum class FriendDeed { Ask, TakeBack, Accept, Reject, Remove, Block, Unblock, Rename, BlockOfficial, UnblockOfficial, Dismiss };
    quint64 befriend(const QString &account, const QString &id, FriendDeed deed, const QString &words = {});
    // The answers of both are collected with takeGroup.
    quint64 loadGroup(const QString &account, const QString &group);
    quint64 lookAtLink(const QString &account, const QString &link);
    Group takeGroup(quint64 request);
    // The same as in the bridge, where it says what they need.
    enum class GroupDeed { Add, Remove, Rename, Promote, Demote, HandOver, Leave, LeaveSilently, Dissolve, OpenLink, CloseLink,
                           LetIn, TurnAway };
    quint64 actInGroup(const QString &account, const QString &group, GroupDeed deed, const QStringList &people = {},
                       const QString &words = {});
    quint64 setGroupSetting(const QString &account, const QString &group, int setting, bool on);
    quint64 setGroupPicture(const QString &account, const QString &group, const QByteArray &jpeg);
    quint64 createGroup(const QString &account, const QString &name, const QStringList &people);
    QString takeCreated(quint64 request);
    quint64 joinGroup(const QString &account, const QString &link);
    static constexpr int PartlyError = 10;
    static constexpr int WaitingError = 11;
    // Sends what messages say to all of these conversations, in this order.
    quint64 forward(const QString &account, const QList<qint64> &localIds, const QStringList &conversationKeys);
    // The contact card of someone from the list of contacts.
    quint64 sendContact(const QString &account, const QString &conversationKey, const QString &person);
    // Fetches a film or a moving picture. The request names it afterwards, and `progress` tells how much of
    // it is here.
    quint64 openFilm(const QString &account, const QString &url, bool silent);
    // To be called once it is there. It is halted at its first picture.
    bool showFilm(quint64 film);
    FilmState filmState(quint64 film) const;
    // The picture to be seen now, or none if it is still the last one.
    QImage takeFilmPicture(quint64 film);
    void playFilm(quint64 film);
    void pauseFilm(quint64 film);
    void seekFilm(quint64 film, quint32 position);
    // 1 is as it was filmed. Voices stay as high as they are.
    void setFilmSpeed(quint64 film, double speed);
    void silenceFilm(quint64 film, bool silent);
    // Also gives up fetching it.
    void closeFilm(quint64 film);
    // Succeeds if a code is needed to open the interface.
    quint64 hasPasscode();
    // Rejected if it is wrong, and rate limited for so many seconds after too many wrong ones.
    quint64 checkPasscode(const QString &code);
    int passcodeWait() const;
    // Takes the code away if `fresh` is empty.
    quint64 changePasscode(const QString &old, const QString &fresh);
    // Deletes the data of all accounts, and then the code.
    quint64 forgetPasscode();
    // Opens the microphone, of which there is one for all accounts.
    quint64 startRecording();
    // To be asked for several times a second meanwhile.
    RecorderState recordingState() const;
    void cancelRecording();
    // Closes the microphone and sends what was said.
    quint64 sendRecording(const QString &account, const QString &conversationKey);
    // What everyone in the conversation is reminded of. All three end with the list as it is then; works once.
    // Whether there is a newer version of the application than this one.
    quint64 lookForUpdate(const QString &current);
    NewVersion takeRelease(quint64 request);
    // The file of the version found last whose name ends like that. takePath tells where it is.
    quint64 fetchUpdate(const QString &ending, const QString &folder);
    // Brings in what the phone has since then. `progressed` with this request tells that it has moved on.
    quint64 bringHistory(const QString &account, qint64 from);
    HistoryState historyState(const QString &account) const;
    void cancelHistory(const QString &account);
    // The history in one file that opens with the password. `progress` and `cancel` work for both, and
    // `takeSize` tells how many messages the file has.
    quint64 backUp(const QString &account, const QString &path, const QString &password);
    // From then on, only the devices of both people can read what is written there.
    quint64 encrypt(const QString &account, const QString &conversationKey);
    bool isEncrypted(const QString &account, const QString &conversationKey) const;
    // Whether the keys of the other person are not what they were. `trust` says that it is fine.
    bool isDoubted(const QString &account, const QString &conversationKey) const;
    quint64 trust(const QString &account, const QString &conversationKey);
    // Sixty digits that both people can compare.
    quint64 loadSafetyCode(const QString &account, const QString &conversationKey);
    QString takeSafetyCode(quint64 request);
    // Hands the messages that are here to the phone, where somebody has to agree in the end.
    quint64 backUpForPhone(const QString &account);
    // Both sides of moving the history to another computer in the same network. `address` can be empty.
    quint64 offerHistory(const QString &account, const QString &code);
    quint64 fetchHistory(const QString &account, const QString &code, const QString &address);
    static QString newMovingCode();
    // Where other computers can reach this one, or empty.
    static QString ownAddress();
    quint64 takeIn(const QString &account, const QString &path, const QString &password);
    // Polls and notes of a group.
    quint64 loadBoard(const QString &account, const QString &group);
    QList<BoardEntry> takeBoard(quint64 request);
    quint64 loadPoll(const QString &account, qint64 poll);
    PollState takePoll(quint64 request);
    quint64 createPoll(const QString &account, const QString &group, const QString &question, const QStringList &options,
                       const PollRules &rules);
    // Chooses exactly these answers, or none.
    quint64 vote(const QString &account, const QString &group, qint64 poll, const QList<qint64> &options);
    quint64 addPollOption(const QString &account, const QString &group, qint64 poll, const QString &text, const QList<qint64> &chosen);
    quint64 closePoll(const QString &account, const QString &group, qint64 poll);
    // Shows it at the end of the conversation again.
    quint64 sharePoll(const QString &account, const QString &group, qint64 poll);
    // A new one if `note` is empty.
    quint64 saveNote(const QString &account, const QString &group, const QString &note, const QString &text);
    quint64 removeNote(const QString &account, const QString &group, const QString &note);
    quint64 loadReminders(const QString &account, const QString &conversationKey);
    quint64 createReminder(const QString &account, const QString &conversationKey, const QString &title, qint64 start, int repeat);
    quint64 changeReminder(const QString &account, const QString &conversationKey, const QString &id, const QString &title, qint64 start, int repeat);
    quint64 answerReminder(const QString &account, const QString &conversationKey, const QString &id, bool comes);
    quint64 removeReminder(const QString &account, const QString &conversationKey, const QString &id);
    QList<ReminderRow> takeReminders(quint64 request);
    // The ids of those of a group who come, and of those who do not.
    quint64 loadReminderAnswers(const QString &account, const QString &id);
    QPair<QStringList, QStringList> takeReminderAnswers(quint64 request);
    // Texts that wait for their time.
    quint64 loadLater(const QString &account, const QString &conversationKey);
    QList<LaterRow> takeLater(quint64 request);
    quint64 sendLaterNow(const QString &account, qint64 id);
    quint64 removeLater(const QString &account, qint64 id);
    // What is written in a picture, in the order in which one reads.
    quint64 loadWords(const QString &account, const QString &url);
    QList<PictureWord> takeWords(quint64 request);
    // Nobody looks at pictures any more, so what reads them can go.
    void closeEyes();
    // Messages that everyone in the conversation keeps in sight. All three end with a new list.
    quint64 loadPins(const QString &account, const QString &conversationKey);
    quint64 pinMessage(const QString &account, const QString &conversationKey, qint64 localId, const QString &words);
    // A note or a poll of a group, by its id on the board.
    quint64 pinItem(const QString &account, const QString &conversationKey, bool isPoll, const QString &item);
    // Before all others.
    quint64 pinFirst(const QString &account, const QString &conversationKey, const QString &id);
    quint64 releasePin(const QString &account, const QString &conversationKey, const QString &id);
    QList<PinRow> takePins(quint64 request);
    // Where the message is that is quoted or pinned.
    quint64 findOriginal(const QString &account, const QString &conversationKey, const Quote &quote);
    qint64 takePlace(quint64 request);
    // The bank card at the address of a message. Works once.
    // Something that never changes, whose SHA-256 is `sum`.
    quint64 loadExactly(const QString &account, const QString &url, const QString &sum);
    QByteArray takeBytes(quint64 request);
    quint64 loadBankCard(const QString &account, const QString &url);
    BankCard takeBankCard(quint64 request);
    // A PNG of the code with which money is sent to an account, or empty. `bin` names the bank between banks.
    static QByteArray accountCode(const QString &bin, const QString &number);
    // By the name that the service gives it. Leads to the settings as they are then.
    quint64 changeSetting(const QString &account, const QString &name, qint64 value);
    AccountSettings takeAccountSettings(quint64 request);
    // Everyone in a group. Collect them with the same request number. Works once.
    quint64 loadMembers(const QString &account, const QString &groupId);
    QList<ContactRow> takeMembers(quint64 request);

    // How a picture is to be shown, in pixels. 0 does not limit.
    struct Frame
    {
        QSize size;
        bool fill = false; // cuts off what sticks out
        int radius = 0;    // of the corners
    };
    quint64 loadPicture(const QString &account, const QString &url, const Frame &frame);
    // Null unless the request has been answered with success. Works once.
    QImage takePicture(quint64 request);
    // Nothing is overwritten. takePath tells where the file is once the request is answered.
    quint64 saveFile(const QString &account, const QString &url, const QString &folder, const QString &name);
    QString takePath(quint64 request);
    // Between 0 and 1, or negative if nobody knows.
    double progress(quint64 request) const;
    // Gives up on a picture or a transfer. It will not be answered.
    void cancel(quint64 request);

    // See crates/im-bridge/src/fake.rs for what can be said.
    void tellFakeServer(const QString &action, const QString &argument = {});
    enum class TestHook { Panic, KeepMarking, OutliveClient };
    // Does nothing useful unless built with test hooks.
    quint64 runTestHook(TestHook hook);

signals:
    void accountsChanged();
    void loginChanged(quint64 id);
    void conversationsChanged(const QString &account);
    void contactsChanged(const QString &account);
    void messagesChanged(const QString &account, const QString &conversationKey);
    void typing(const QString &account, const QString &conversationKey, const QString &person);
    // Somewhere there is a reminder or a pinned message more or less, or a poll or a note has changed.
    void remindersChanged(const QString &account);
    void laterChanged(const QString &account);
    void progressed(quint64 request);
    // Files on their way out have moved on.
    void sendingChanged(const QString &account);
    // The call has moved on, or there is a new one.
    void callChanged();
    void commandDone(quint64 request, int errorCode); // 0 is success

private:
    CoreClient();
    void deliverChanges();
    template<typename Start>
    static std::unique_ptr<CoreClient> create(Start start);

    struct Private;
    std::unique_ptr<Private> d;
};
