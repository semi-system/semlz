#include "ConversationModel.h"

#include "ContentText.h"
#include "Language.h"
#include "PictureProvider.h"
#include "Preferences.h"
#include "TimeText.h"

#include <algorithm>

using namespace Qt::StringLiterals;

// On one line, and with the writer where it is not obvious.
static QString previewOf(const ConversationRow &row)
{
    const QString text = row.previewRecalled ? words(u"content.recalled"_s) : contentText(row.previewKind, row.preview).simplified();
    if (row.previewOutgoing)
        return words(u"content.mine"_s, {{u"text"_s, text}});
    const bool group = row.key.startsWith(u"g:");
    return group && !row.previewSender.isEmpty() ? row.previewSender + u": "_s + text : text;
}

ConversationModel::ConversationModel(CoreClient *core, QObject *parent)
    : RowModel(parent), m_core(core)
{
    connect(&Language::instance(), &Language::changed, this, [this] {
        ++m_revision;
        emit updated();
    });
    m_silenceEnds.setSingleShot(true);
    connect(&m_silenceEnds, &QTimer::timeout, this, [this] {
        if (!m_rows.isEmpty())
            emit dataChanged(index(0), index(int(m_rows.size()) - 1), {MutedRole});
        show();
    });
    if (!core)
        return;
    connect(core, &CoreClient::conversationsChanged, this, [this](const QString &account) {
        if (account == m_account)
            refresh();
    });
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (m_asked.remove(request) && errorCode)
            emit changeFailed();
        if (m_lifetimes.remove(request) && errorCode) {
            if (errorCode == CoreClient::RejectedError)
                emit lifetimeRefused();
            else
                emit changeFailed();
        }
        if (request == m_pinRequest) {
            m_pinRequest = 0;
            if (errorCode)
                emit pinRefused(errorCode == CoreClient::RejectedError);
            else
                emit pinSaved();
        }
    });
}

void ConversationModel::setAccount(const QString &account)
{
    if (account == m_account)
        return;
    m_account = account;
    m_hiddenOpen = false;
    clearRows(m_rows);
    m_all.clear();
    setFilter({});
    emit accountChanged();
    refresh();
}

int ConversationModel::asideUnread() const
{
    return int(std::ranges::count_if(m_all, [](const ConversationRow &row) { return row.aside && !row.hidden && (row.unread > 0 || row.marked); }));
}

void ConversationModel::setTwoBoxes(bool on)
{
    if (m_core)
        ask(m_core->setTwoBoxes(m_account, on));
}

void ConversationModel::setAside(const QString &key, bool aside)
{
    if (m_core)
        ask(m_core->setAside(m_account, key, aside));
}

void ConversationModel::setRows(const QList<ConversationRow> &rows)
{
    m_all = rows;
    m_twoBoxes = m_core && !m_account.isEmpty() && m_core->hasTwoBoxes(m_account);
    if (!m_twoBoxes && m_filter == u"aside")
        setFilter({});
    show();
    ++m_revision;
    emit updated();
}

void ConversationModel::show()
{
    QList<ConversationRow> rows = m_all;
    rows.removeIf([only = m_filter == u"hidden"](const ConversationRow &row) { return row.hidden != only; });
    if (m_filter == u"hidden")
        ;
    else if (m_filter.isEmpty())
        rows.removeIf([](const ConversationRow &row) { return row.aside; });
    else if (m_filter == u"aside")
        rows.removeIf([](const ConversationRow &row) { return !row.aside; });
    else if (m_filter == u"unread")
        rows.removeIf([](const ConversationRow &row) { return row.unread == 0 && !row.marked; });
    else
        rows.removeIf([label = m_filter.toLongLong()](const ConversationRow &row) { return row.label != label; });
    replaceRows(m_rows, rows, [](const ConversationRow &row) { return row.key; });

    const qint64 now = QDateTime::currentMSecsSinceEpoch();
    qint64 next = now + 24 * 3600 * 1000;
    for (const ConversationRow &row : m_all) {
        if (row.mutedUntil > now)
            next = std::min(next, row.mutedUntil);
    }
    m_silenceEnds.start(int(next - now) + 1);
}

void ConversationModel::setLabels(const QList<LabelRow> &labels)
{
    if (labels == m_labels)
        return;
    m_labels = labels;
    emit labelsChanged();
    // The label that was looked at may be gone.
    const qint64 shown = m_filter.toLongLong();
    if (shown && std::ranges::find(m_labels, shown, &LabelRow::id) == m_labels.end())
        setFilter({});
    if (!m_rows.isEmpty())
        emit dataChanged(index(0), index(int(m_rows.size()) - 1), {LabelColorRole});
}

QVariantList ConversationModel::labels() const
{
    QVariantList labels;
    for (const LabelRow &label : m_labels)
        labels.append(QVariantMap{{u"id"_s, label.id}, {u"name"_s, label.name}, {u"color"_s, label.color}});
    return labels;
}

void ConversationModel::setFilter(const QString &filter)
{
    if (filter == m_filter)
        return;
    m_filter = filter;
    show();
    emit filterChanged();
}

void ConversationModel::ask(quint64 request)
{
    m_asked.insert(request);
}

bool ConversationModel::openHidden(const QString &digits)
{
    if (!m_core || !m_core->opensHidden(m_account, digits))
        return false;
    m_hiddenOpen = true;
    setFilter(u"hidden"_s);
    ++m_revision;
    emit updated();
    return true;
}

void ConversationModel::closeHidden()
{
    if (!m_hiddenOpen)
        return;
    m_hiddenOpen = false;
    if (m_filter == u"hidden")
        setFilter({});
    ++m_revision;
    emit updated();
}

bool ConversationModel::isCovered(const QString &key) const
{
    const auto row = std::ranges::find(m_all, key, &ConversationRow::key);
    return !m_hiddenOpen && row != m_all.end() && row->hidden;
}

bool ConversationModel::hasHiddenPin() const
{
    return m_core && m_core->hasHiddenPin(m_account);
}

void ConversationModel::setHiddenPin(const QString &old, const QString &fresh)
{
    if (m_core && !m_pinRequest)
        m_pinRequest = m_core->setHiddenPin(m_account, old, fresh);
}

void ConversationModel::setHidden(const QString &key, bool hidden)
{
    if (m_core)
        ask(m_core->setHidden(m_account, key, hidden));
}

static constexpr qint64 DayMs = 24 * 3600 * 1000;

void ConversationModel::setLifetime(const QString &key, int days)
{
    if (m_core)
        m_lifetimes.insert(m_core->setLifetime(m_account, key, days * DayMs));
}

int ConversationModel::lifetimeOf(const QString &key) const
{
    const auto row = std::ranges::find(m_all, key, &ConversationRow::key);
    return row == m_all.end() ? 0 : int((row->lifetime + DayMs - 1) / DayMs);
}

void ConversationModel::setPinned(const QString &key, bool pinned)
{
    if (m_core)
        ask(m_core->setPinned(m_account, key, pinned));
}

void ConversationModel::setUnread(const QString &key, bool unread)
{
    if (!m_core)
        return;
    if (unread)
        ask(m_core->setMarked(m_account, key, true));
    else
        m_core->markRead(m_account, key, Preferences::instance().property("tellSeen").toBool());
}

void ConversationModel::clear(const QString &key)
{
    if (m_core)
        ask(m_core->clearConversation(m_account, key));
}

void ConversationModel::saveLabel(qint64 id, const QString &name, const QString &color)
{
    if (m_core)
        ask(m_core->saveLabel(m_account, id, name, color));
}

void ConversationModel::removeLabel(qint64 id)
{
    if (m_core)
        ask(m_core->removeLabel(m_account, id));
}

void ConversationModel::mute(const QString &key, Silence silence)
{
    if (m_core)
        ask(m_core->mute(m_account, key, lengthOf(silence, QDateTime::currentDateTime())));
}

qint64 ConversationModel::lengthOf(Silence silence, const QDateTime &now)
{
    switch (silence) {
    case NotAtAll:
        return 0;
    case Hour:
        return 3600;
    case FourHours:
        return 4 * 3600;
    case UntilMorning: {
        const QTime morning(8, 0);
        return now.secsTo(QDateTime(now.time() < morning ? now.date() : now.date().addDays(1), morning));
    }
    case Always:
        break;
    }
    return -1;
}

void ConversationModel::setLabel(const QString &key, qint64 label)
{
    if (m_core)
        ask(m_core->setLabel(m_account, key, label));
}

QStringList ConversationModel::allKeys() const
{
    QStringList keys;
    for (const ConversationRow &row : m_all) {
        if (m_hiddenOpen || !row.hidden)
            keys.append(row.key);
    }
    return keys;
}

int ConversationModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant ConversationModel::data(const QModelIndex &index, int role) const
{
    const ConversationRow *row = rowAt(m_rows, index);
    if (!row)
        return {};
    switch (role) {
    case KeyRole:
        return row->key;
    case TitleRole:
    case Qt::DisplayRole:
        return nameText(row->title);
    case PreviewRole:
        return previewOf(*row);
    case TimestampRole:
        return row->timestamp;
    case TimeRole:
        return listTime(row->timestamp, QDateTime::currentDateTime());
    case UnreadRole:
        return row->unread;
    case AvatarRole:
        return PictureProvider::face(m_account, row->title, row->avatar);
    case PinnedRole:
        return row->pinned;
    case MutedRole:
        return row->mutedUntil > QDateTime::currentMSecsSinceEpoch();
    case MarkedRole:
        return row->marked;
    case AsideRole:
        return row->aside;
    case HiddenRole:
        return row->hidden;
    case LifetimeRole:
        return lifetimeOf(row->key);
    case LabelRole:
        return row->label;
    case LabelColorRole: {
        const auto label = std::ranges::find(m_labels, row->label, &LabelRow::id);
        return label == m_labels.end() ? QString() : label->color;
    }
    }
    return {};
}

QHash<int, QByteArray> ConversationModel::roleNames() const
{
    return {{KeyRole, "key"},
            {TitleRole, "title"},
            {PreviewRole, "preview"},
            {TimestampRole, "timestamp"},
            {TimeRole, "time"},
            {UnreadRole, "unread"},
            {AvatarRole, "avatar"},
            {PinnedRole, "pinned"},
            {MutedRole, "muted"},
            {LabelRole, "label"},
            {LabelColorRole, "labelColor"},
            {MarkedRole, "marked"}, {AsideRole, "aside"},
            {HiddenRole, "hidden"},
            {LifetimeRole, "lifetime"}};
}

void ConversationModel::refresh()
{
    if (!m_core)
        return;
    setLabels(m_core->labels(m_account));
    setRows(m_core->conversations(m_account));
}

QString ConversationModel::titleOf(const QString &key) const
{
    const auto row = std::ranges::find(m_all, key, &ConversationRow::key);
    return row == m_all.end() ? QString() : nameText(row->title);
}

bool ConversationModel::isPinned(const QString &key) const
{
    const auto row = std::ranges::find(m_all, key, &ConversationRow::key);
    return row != m_all.end() && row->pinned;
}

bool ConversationModel::isMuted(const QString &key) const
{
    const auto row = std::ranges::find(m_all, key, &ConversationRow::key);
    return row != m_all.end() && row->mutedUntil > QDateTime::currentMSecsSinceEpoch();
}

QString ConversationModel::avatarOf(const QString &key) const
{
    const auto row = std::ranges::find(m_all, key, &ConversationRow::key);
    return row == m_all.end() ? QString() : PictureProvider::face(m_account, row->title, row->avatar);
}
