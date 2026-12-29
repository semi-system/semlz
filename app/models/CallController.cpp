#include "CallController.h"

#include "ContentText.h"
#include "Language.h"
#include "Names.h"
#include "PictureProvider.h"
#include "Preferences.h"

#include <QDateTime>
#include <QDesktopServices>
#include <QFile>
#include <QFileInfo>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QPainter>
#include <QRegularExpression>
#include <QScreen>
#include <QUrl>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

// In the pixels of the screens themselves. Where a screen begins is never enlarged, unlike its size.
QRect placeOf(const QScreen *screen)
{
    const QRect place = screen->geometry();
    return {place.topLeft(), (QSizeF(place.size()) * screen->devicePixelRatio()).toSize()};
}

} // namespace

CallController::CallController(CoreClient *core, QObject *parent) : QObject(parent), m_core(core)
{
    connect(qGuiApp, &QGuiApplication::screenAdded, this, &CallController::screensChanged);
    connect(qGuiApp, &QGuiApplication::screenRemoved, this, &CallController::screensChanged);
    connect(&Language::instance(), &Language::changed, this, &CallController::screensChanged);
    connect(&Language::instance(), &Language::changed, this, &CallController::changed);
    m_clock.setInterval(100);
    connect(&m_clock, &QTimer::timeout, this, &CallController::refresh);
    // How it ended can be read for a while, and where a file is.
    m_end.setSingleShot(true);
    m_end.setInterval(4000);
    connect(&m_end, &QTimer::timeout, this, &CallController::dismiss);
    if (!core)
        return;
    connect(core, &CoreClient::callChanged, this, &CallController::refresh);
    connect(core, &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_request) {
            m_request = 0;
            if (errorCode)
                emit failed();
        } else if (request == m_search) {
            m_search = 0;
            if (errorCode)
                return;
            QVariantList sorts[3];
            for (const DeviceRow &device : m_core->takeDevices(request))
                sorts[device.sort].append(QVariantMap{{u"id"_s, device.id}, {u"name"_s, device.name}});
            const QVariantMap found{{u"microphone"_s, sorts[DeviceRow::Microphone]},
                                    {u"loudspeaker"_s, sorts[DeviceRow::Loudspeaker]},
                                    {u"camera"_s, sorts[DeviceRow::Camera]}};
            if (std::exchange(m_devices, found) != found)
                emit devicesChanged();
        } else if (const auto asked = m_asked.constFind(request); asked != m_asked.constEnd()) {
            const Known who = *asked;
            m_asked.erase(asked);
            if (errorCode)
                return;
            if (who.second.startsWith(u"g:")) {
                const Group group = m_core->takeGroup(request);
                m_known[who] = {nameText(group.name), PictureProvider::source(who.first, group.avatar)};
            } else {
                const Person person = m_core->takePerson(request);
                m_known[who] = {nameText(person.name), PictureProvider::source(who.first, person.avatar)};
            }
            emit changed();
        } else if (request == m_group) {
            m_group = 0;
            if (errorCode)
                return;
            const Group group = m_core->takeGroup(request);
            if (group.id != m_call.group)
                return;
            m_members = group.members;
            m_name = nameText(group.name);
            m_avatar = PictureProvider::source(m_call.account, group.avatar);
            dress(); // Their names are known now.
            emit changed();
        } else if (request == m_person) {
            m_person = 0;
            if (errorCode)
                return;
            const Person person = m_core->takePerson(request);
            if (person.id != m_call.person)
                return;
            m_name = nameText(person.name);
            m_avatar = PictureProvider::source(m_call.account, person.avatar);
            emit changed();
        }
    });
    refresh();
}

void CallController::refresh()
{
    const CallRow before = std::exchange(m_call, m_core->call());
    QList<CallRow> ringing = m_core->ringingCalls();
    if (ringing.size() == 1 && ringing.first().number == m_call.number)
        ringing.clear(); // The only one there is.
    const bool sameRinging = m_ringing == ringing;
    m_ringing = ringing;
    if (m_ringing.isEmpty())
        m_known.clear();
    for (const CallRow &call : std::as_const(m_ringing)) {
        look(call.account, u"d:"_s + call.person);
        if (!call.group.isEmpty())
            look(call.account, u"g:"_s + call.group);
    }
    if (m_call.person != before.person || m_call.account != before.account || m_call.group != before.group)
        findName();
    dress();
    if (m_call.level != before.level)
        emit levelChanged();
    if (step() == Talking)
        m_clock.start();
    else
        m_clock.stop();
    if (!active() || busy())
        m_end.stop();
    else if (!m_end.isActive())
        m_end.start();
    // The clock ticks ten times a second, but what it shows is a second.
    CallRow same = before;
    same.level = m_call.level;
    if (same.talked / 1000 == m_call.talked / 1000)
        same.talked = m_call.talked;
    if (!(same == m_call) || !sameRinging)
        emit changed();
}

void CallController::dress()
{
    if (std::exchange(m_dressedFor, m_call.number) != m_call.number)
        m_dressed.clear();
    for (const CallPartner &one : std::as_const(m_call.others)) {
        const QString name = nameOf(one.person);
        if (m_dressed.value(one.id) == name)
            continue;
        m_dressed.insert(one.id, name);
        // As in Theme.qml and Avatar.qml.
        static const QColor tints[]{0xb4552d, 0x5a7d2a, 0x23788a, 0x4763b8, 0x8a4fa3, 0xa8456b};
        QFont font = QGuiApplication::font();
        QImage card(480, 360, QImage::Format_RGBA8888);
        card.fill(QColor(0x16191d));
        {
            QPainter painter(&card);
            painter.setRenderHint(QPainter::Antialiasing);
            const QRectF face(180, 110, 120, 120);
            painter.setPen(Qt::NoPen);
            painter.setBrush(tints[Names::tint(name, int(std::size(tints)))]);
            painter.drawEllipse(face);
            font.setPixelSize(48);
            font.setWeight(QFont::DemiBold);
            painter.setFont(font);
            painter.setPen(Qt::white);
            painter.drawText(face, Qt::AlignCenter, Names::initial(name));
        }
        font.setPixelSize(16);
        font.setWeight(QFont::Normal);
        const QFontMetrics metrics(font);
        const QString shown = metrics.elidedText(name, Qt::ElideRight, 280);
        QImage label((metrics.horizontalAdvance(shown) + 24 + 1) & ~1, 32, QImage::Format_RGBA8888);
        label.fill(QColor(0x16191d));
        {
            QPainter painter(&label);
            painter.setFont(font);
            painter.setPen(Qt::white);
            painter.drawText(label.rect(), Qt::AlignCenter, shown);
        }
        m_core->dressPartner(one.id, card, label);
    }
}

void CallController::look(const QString &account, const QString &key)
{
    const Known who{account, key};
    if (key.size() < 3 || m_known.contains(who))
        return;
    m_known.insert(who, {});
    if (key.startsWith(u"g:")) {
        m_asked.insert(m_core->loadGroup(account, key.sliced(2)), who);
        return;
    }
    const QList<ContactRow> contacts = m_core->contacts(account);
    const auto known = std::ranges::find(contacts, key, &ContactRow::key);
    if (known == contacts.end())
        m_asked.insert(m_core->loadPerson(account, key.sliced(2)), who);
    else
        m_known[who] = {nameText(known->name), PictureProvider::source(account, known->avatar)};
}

QVariantList CallController::waiting() const
{
    if (m_ringing.isEmpty())
        return {};
    const QList<AccountRow> accounts = m_core->accounts();
    QVariantList list;
    for (const CallRow &call : m_ringing) {
        const auto account = std::ranges::find(accounts, call.account, &AccountRow::id);
        const QString ours = account == accounts.end() ? QString() : nameText(account->name);
        const auto caller = m_known.value({call.account, u"d:"_s + call.person});
        const auto shown = call.inGroup ? m_known.value({call.account, u"g:"_s + call.group}) : caller;
        const bool hidden = m_discreet || !Preferences::instance().choiceOf(call.account, "notifyContent").toBool();
        const auto named = [hidden](const QString &name) {
            return hidden ? words(u"call.someone"_s) : name.isEmpty() ? words(u"person.unnamed"_s) : name;
        };
        const QString info = call.inGroup ? u"call.waiting.group"_s : call.video ? u"call.waiting.video"_s : u"call.waiting.voice"_s;
        list.append(QVariantMap{{u"number"_s, call.number},
                                {u"name"_s, named(shown.first)},
                                {u"avatar"_s, hidden ? QString() : shown.second},
                                {u"info"_s, words(info, {{u"account"_s, ours}, {u"name"_s, named(caller.first)}})}});
    }
    return list;
}

void CallController::pick(quint64 number)
{
    if (m_core)
        m_core->pickCall(number);
}

void CallController::decline(quint64 number)
{
    if (m_core)
        m_core->declineCall(number);
}

void CallController::findName()
{
    m_name.clear();
    m_avatar.clear();
    m_person = 0;
    m_group = 0;
    m_members.clear();
    m_contacts.clear();
    if (!active())
        return;
    m_contacts = m_core->contacts(m_call.account);
    if (inGroup()) {
        if (!m_call.group.isEmpty())
            m_group = m_core->loadGroup(m_call.account, m_call.group);
        return;
    }
    const ContactRow *known = contactOf(m_call.person);
    if (!known) {
        m_person = m_core->loadPerson(m_call.account, m_call.person);
        return;
    }
    m_name = nameText(known->name);
    m_avatar = PictureProvider::source(m_call.account, known->avatar);
}

const ContactRow *CallController::contactOf(const QString &person) const
{
    const auto known = std::ranges::find(m_contacts, u"d:"_s + person, &ContactRow::key);
    return known == m_contacts.end() ? nullptr : &*known;
}

QString CallController::nameOf(const QString &person) const
{
    const ContactRow *known = contactOf(person);
    const auto member = std::ranges::find(m_members, person, &GroupMember::id);
    const QString name = known ? known->name : member != m_members.end() ? member->name : QString();
    return name.isEmpty() ? words(u"person.unnamed"_s) : nameText(name);
}

QSize CallController::sightOf(quint32 partner) const
{
    const auto who = std::ranges::find(m_call.others, partner, &CallPartner::id);
    return m_discreet || who == m_call.others.end() ? QSize() : who->sight;
}

bool CallController::seesPartners() const
{
    return !m_discreet && std::ranges::any_of(m_call.others, [](const CallPartner &one) { return !one.sight.isEmpty(); });
}

QVariantList CallController::partners() const
{
    QVariantList list;
    if (m_discreet)
        return list;
    for (const CallPartner &one : m_call.others) {
        const auto member = std::ranges::find(m_members, one.person, &GroupMember::id);
        list.append(QVariantMap{{u"partner"_s, one.id},
                                {u"name"_s, nameOf(one.person)},
                                {u"avatar"_s, member == m_members.end() ? QString() : PictureProvider::source(m_call.account, member->avatar)},
                                {u"silent"_s, one.silent},
                                {u"sight"_s, one.sight}});
    }
    return list;
}

QVariantList CallController::absent() const
{
    QVariantList list;
    if (!inGroup() || m_discreet || m_call.others.size() + 1 >= MostInGroup)
        return list;
    const QList<AccountRow> accounts = m_core->accounts();
    const auto ours = std::ranges::find(accounts, m_call.account, &AccountRow::id);
    for (const GroupMember &member : m_members) {
        const bool here = std::ranges::find(m_call.others, member.id, &CallPartner::person) != m_call.others.end();
        if (!here && (ours == accounts.end() || member.id != ours->person))
            list.append(QVariantMap{{u"id"_s, member.id}, {u"name"_s, nameOf(member.id)}, {u"avatar"_s, PictureProvider::source(m_call.account, member.avatar)}});
    }
    return list;
}

void CallController::add(const QString &person)
{
    if (m_core)
        m_core->addToCall({person});
}

QString CallController::others() const
{
    if (!inGroup() || m_discreet || step() != Talking)
        return {};
    if (m_call.others.isEmpty())
        return words(u"call.group.alone"_s);
    QStringList names;
    for (const CallPartner &partner : m_call.others) {
        const QString name = nameOf(partner.person);
        names.append(partner.silent ? words(u"call.group.silent"_s, {{u"name"_s, name}}) : name);
    }
    return words(u"call.group.others"_s, {{u"count"_s, names.size()}, {u"names"_s, names.join(u", "_s)}});
}

void CallController::setDiscreet(bool discreet)
{
    if (discreet == m_discreet)
        return;
    m_discreet = discreet;
    emit changed();
}

static QString clock(qint64 seconds)
{
    const QString rest = u"%1:%2"_s.arg(seconds / 60 % 60, 2, 10, u'0').arg(seconds % 60, 2, 10, u'0');
    return seconds < 3600 ? rest : u"%1:%2"_s.arg(seconds / 3600).arg(rest);
}

QString CallController::tapeTime() const
{
    return clock(qMax<qint64>(0, m_call.tapeSeconds));
}

QString CallController::tapeName() const
{
    return QFileInfo(m_call.tapeFile).fileName();
}

QString CallController::status() const
{
    const auto time = [this] { return clock(m_call.talked / 1000); };
    switch (step()) {
    case None:
        return {};
    case Calling:
        return words(u"call.calling"_s);
    case Ringing:
        if (inGroup())
            return words(u"call.group.incoming"_s, {{u"name"_s, m_discreet ? words(u"call.someone"_s) : nameOf(m_call.person)}});
        return words(!incoming() ? u"call.ringing"_s : video() ? u"call.incomingVideo"_s : u"call.incoming"_s);
    case Connecting:
        return words(u"call.connecting"_s);
    case Talking:
        return held() ? words(u"call.held"_s, {{u"time"_s, time()}}) : time();
    case HungUp:
        return words(u"call.ended"_s, {{u"time"_s, time()}});
    case GivenUp:
        return words(incoming() ? u"call.missed"_s : u"call.givenUp"_s);
    case Declined:
        return words(incoming() ? u"call.declinedHere"_s : u"call.declined"_s);
    case NoAnswer:
        return words(incoming() ? u"call.missed"_s : u"call.noAnswer"_s);
    case Elsewhere:
        return words(u"call.elsewhere"_s);
    case Refused:
        return words(u"call.refused"_s);
    case Lost:
        return words(u"call.lost"_s);
    case NoDevice:
        return words(u"call.noDevice"_s);
    }
    return {};
}

bool CallController::canCall(const QString &conversationKey, const QString &notesKey)
{
    return conversationKey.startsWith(u"d:") && conversationKey != notesKey;
}

void CallController::call(const QString &account, const QString &conversationKey, bool shows)
{
    if (m_core && !busy() && conversationKey.startsWith(u"d:"))
        m_request = m_core->startCall(account, conversationKey.sliced(2), shows);
}

void CallController::callGroup(const QString &account, const QString &conversationKey, const QStringList &people, bool shows)
{
    if (!m_core || busy() || !conversationKey.startsWith(u"g:"))
        return;
    QStringList ids;
    for (const QString &key : people)
        ids.append(key.sliced(2));
    m_request = m_core->startGroupCall(account, conversationKey.sliced(2), ids, shows);
}

void CallController::show(bool shows)
{
    if (m_core)
        m_core->showInCall(shows);
}

QStringList CallController::screens() const
{
    // There, only the portal of the desktop could do it.
    if (QGuiApplication::platformName().startsWith(u"wayland"_s))
        return {};
    QStringList names;
    for (const QScreen *screen : QGuiApplication::screens()) {
        const QSize size = placeOf(screen).size();
        names.append(words(u"call.screen.name"_s, {{u"number"_s, names.size() + 1}, {u"width"_s, size.width()}, {u"height"_s, size.height()}}));
    }
    return names;
}

void CallController::showScreen(int index)
{
    if (const QScreen *screen = QGuiApplication::screens().value(index); m_core && screen)
        m_core->showScreenInCall(index, placeOf(screen));
}

void CallController::tape(bool on)
{
    if (!m_core)
        return;
    if (!on) {
        m_core->tapeCall({});
        return;
    }
    // The name as it was given may have what no file can.
    static const QRegularExpression forbidden(u"[\\x00-\\x1f\\\\/:*?\"<>|]"_s);
    const QString who = (m_name.isEmpty() ? words(u"call.title"_s) : m_name.left(60)).replace(forbidden, u"_"_s).trimmed();
    const QString when = QDateTime::currentDateTime().toString(u"yyyy-MM-dd HH.mm"_s);
    const QString folder = Preferences::instance().folder("recordings");
    m_core->tapeCall(u"%1/%2 %3"_s.arg(folder, who, when));
}

void CallController::openTape()
{
    if (!m_call.tapeFile.isEmpty())
        QDesktopServices::openUrl(QUrl::fromLocalFile(QFileInfo(m_call.tapeFile).absolutePath()));
}

void CallController::findDevices()
{
    if (m_core && !m_search)
        m_search = m_core->findDevices();
}

QString CallController::codecTerms()
{
    QFile terms(u":/terms/BINARY_LICENSE.txt"_s);
    return terms.open(QIODevice::ReadOnly) ? QString::fromUtf8(terms.readAll()) : QString();
}

void CallController::accept()
{
    if (m_core)
        m_core->acceptCall();
}

void CallController::hangUp()
{
    if (m_core)
        m_core->hangUpCall();
}

void CallController::setMuted(bool muted)
{
    if (m_core)
        m_core->muteCall(muted);
}

void CallController::hold(bool held)
{
    if (m_core)
        m_core->holdCall(held);
}

void CallController::dismiss()
{
    if (m_core)
        m_core->dismissCall();
}
