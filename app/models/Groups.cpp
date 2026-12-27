#include "Groups.h"

#include "PictureProvider.h"

#include <QBuffer>
#include <QImageReader>
#include <QPainter>

using namespace Qt::StringLiterals;

// Of the picture of a group.
constexpr int Side = 640;

void Groups::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!core())
        return;
    connect(messages, &MessageModel::accountChanged, this, [this] {
        setKey({});
        forgetOffer();
    });
    connect(core(), &CoreClient::contactsChanged, this, [this](const QString &account) {
        if (m_messages && account == m_messages->account())
            load();
    });
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_loading) {
            m_loading = 0;
            // What is known stays if there is no answer.
            if (!errorCode)
                take(core()->takeGroup(request));
            else if (errorCode == CoreClient::NotFoundError)
                take({});
            emit loadingChanged();
        } else if (const auto deed = m_deeds.constFind(request); deed != m_deeds.constEnd()) {
            const Kind kind = *deed;
            m_deeds.erase(deed);
            emit busyChanged();
            finish(request, kind, errorCode);
        }
    });
}

void Groups::setKey(const QString &key)
{
    const QString group = key.startsWith(u"g:") ? key : QString();
    if (group == m_key)
        return;
    m_key = group;
    m_loading = 0;
    take({});
    emit keyChanged();
    load();
}

void Groups::load()
{
    if (!core() || m_key.isEmpty())
        return;
    m_loading = core()->loadGroup(m_messages->account(), id());
    emit loadingChanged();
}

void Groups::take(const Group &group)
{
    QVariantList settings;
    for (const bool on : group.settings)
        settings.append(on);
    const QVariantMap next = group.id.isEmpty() ? QVariantMap() : toMap(group);
    if (next != m_group || settings != m_settings) {
        m_group = next;
        m_settings = settings;
        emit groupChanged();
    }
    // Lists that stay the same keep their place on the screen.
    const QVariantList members = toList(group, group.members), waiting = toList(group, group.waiting);
    if (members != m_members || waiting != m_waiting) {
        m_members = members;
        m_waiting = waiting;
        emit membersChanged();
    }
}

QVariantMap Groups::toMap(const Group &group) const
{
    const bool manages = group.role != Group::Member;
    return {{u"id"_s, group.id},
            {u"name"_s, group.name},
            {u"avatar"_s, PictureProvider::source(m_messages->account(), group.avatar)},
            {u"about"_s, group.about},
            {u"total"_s, group.total},
            {u"role"_s, group.role},
            {u"manages"_s, manages},
            {u"mayRename"_s, manages || !group.settings.value(NamesLocked)},
            {u"link"_s, group.link},
            {u"waits"_s, group.settings.value(JoinApproval)}};
}

QVariantList Groups::toList(const Group &group, const QList<GroupMember> &members) const
{
    QVariantList list;
    for (const GroupMember &member : members) {
        // The order of the roles is that of their rights.
        const bool removable = group.role != Group::Member && group.role < member.role;
        list.append(QVariantMap{{u"id"_s, member.id},
                                {u"name"_s, member.name},
                                {u"avatar"_s, PictureProvider::source(m_messages->account(), member.avatar)},
                                {u"role"_s, member.role},
                                {u"removable"_s, removable}});
    }
    return list;
}

void Groups::start(quint64 request, Kind kind)
{
    m_deeds.insert(request, kind);
    emit busyChanged();
}

void Groups::finish(quint64 request, Kind kind, int errorCode)
{
    switch (errorCode) {
    case 0:
        break;
    case CoreClient::PartlyError:
        emit troubled(Partly);
        break;
    case CoreClient::WaitingError:
        forgetOffer();
        emit troubled(HasToWait);
        break;
    case CoreClient::NotFoundError:
        emit troubled(kind == Kind::Look || kind == Kind::Join ? NoSuchGroup : Refused);
        break;
    case CoreClient::RejectedError:
        emit troubled(Refused);
        break;
    default:
        emit troubled(NoAnswer);
    }
    if (errorCode)
        return;
    if (kind == Kind::Leave) {
        emit left();
    } else if (kind == Kind::Create) {
        emit created(core()->takeCreated(request));
    } else if (kind == Kind::Look) {
        m_offered = toMap(core()->takeGroup(request));
        emit offeredChanged();
    } else if (kind == Kind::Join) {
        const QString key = u"g:"_s + m_offered[u"id"_s].toString();
        forgetOffer();
        emit created(key);
    }
}

static QStringList withoutKind(const QStringList &people)
{
    QStringList ids;
    for (const QString &person : people)
        ids.append(person.startsWith(u"d:") ? person.sliced(2) : person);
    return ids;
}

void Groups::act(Deed deed, const QStringList &people, const QString &words)
{
    if (!core() || m_key.isEmpty())
        return;
    const bool leaves = deed == Leave || deed == LeaveSilently || deed == Dissolve;
    start(core()->actInGroup(m_messages->account(), id(), CoreClient::GroupDeed(deed), withoutKind(people), words),
          leaves ? Kind::Leave : Kind::Act);
}

void Groups::set(Setting setting, bool on)
{
    if (core() && !m_key.isEmpty())
        start(core()->setGroupSetting(m_messages->account(), id(), setting, on), Kind::Act);
}

void Groups::setPicture(const QUrl &file)
{
    if (!core() || m_key.isEmpty())
        return;
    QImageReader reader(file.toLocalFile());
    reader.setAutoTransform(true);
    // Large pictures are read smaller, which is faster.
    const QSize size = reader.size();
    if (size.isValid() && qMin(size.width(), size.height()) > Side)
        reader.setScaledSize(size.scaled(Side, Side, Qt::KeepAspectRatioByExpanding));
    const QImage whole = reader.read();
    if (whole.isNull()) {
        emit troubled(BadPicture);
        return;
    }
    const int side = qMin(whole.width(), whole.height());
    const QImage middle = whole.copy((whole.width() - side) / 2, (whole.height() - side) / 2, side, side);
    // JPEG has no transparency, which would become black.
    QImage picture(Side, Side, QImage::Format_RGB32);
    picture.fill(Qt::white);
    QPainter painter(&picture);
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    painter.drawImage(picture.rect(), middle);
    painter.end();
    QByteArray jpeg;
    QBuffer buffer(&jpeg);
    picture.save(&buffer, "JPEG", 90);
    start(core()->setGroupPicture(m_messages->account(), id(), jpeg), Kind::Act);
}

void Groups::create(const QString &name, const QStringList &people)
{
    if (core())
        start(core()->createGroup(m_messages->account(), name, withoutKind(people)), Kind::Create);
}

bool Groups::isLink(const QString &url)
{
    return url.startsWith(u"https://zalo.me/g/");
}

void Groups::look(const QString &link)
{
    if (!core())
        return;
    // Some come with a question mark and where they were shared.
    start(core()->lookAtLink(m_messages->account(), link.section(u'?', 0, 0)), Kind::Look);
}

void Groups::join()
{
    if (core() && !m_offered.isEmpty())
        start(core()->joinGroup(m_messages->account(), m_offered[u"link"_s].toString()), Kind::Join);
}

void Groups::forgetOffer()
{
    if (m_offered.isEmpty())
        return;
    m_offered.clear();
    emit offeredChanged();
}
