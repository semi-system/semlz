#include "OwnProfile.h"

#include "People.h"
#include "PictureProvider.h"
#include "SquareJpeg.h"

#include <QDate>

using namespace Qt::StringLiterals;

void OwnProfile::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!core())
        return;
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request == m_picturesRequest) {
            m_picturesRequest = 0;
            // One can do without them.
            if (errorCode)
                return;
            m_pictures.clear();
            for (const auto &[id, url] : core()->takeMyPictures(request))
                m_pictures.append(QVariantMap{{u"id"_s, id}, {u"source"_s, PictureProvider::source(m_messages->account(), url)}});
            emit picturesChanged();
            return;
        }
        const bool loaded = request == m_loading;
        if (!loaded && !m_requests.remove(request))
            return;
        if (errorCode) {
            m_failed = !loaded;
        } else {
            m_me = core()->takePerson(request);
            emit changed();
        }
        if (loaded) {
            m_loading = 0;
            if (errorCode)
                emit loadingFailed();
            return;
        }
        if (busy())
            return;
        m_picturesRequest = core()->loadMyPictures(m_messages->account());
        emit busyChanged();
        const bool closes = std::exchange(m_closes, false);
        const auto wanted = std::exchange(m_words, {});
        if (std::exchange(m_failed, false))
            emit failed();
        else if (wanted && *wanted != m_me.about)
            emit wordsDropped();
        else if (closes)
            emit saved();
    });
    m_loading = core()->loadMe(messages->account());
    m_picturesRequest = core()->loadMyPictures(messages->account());
}

QString OwnProfile::phone() const
{
    return People::phoneText(m_me.phone);
}

QString OwnProfile::largeAvatar() const
{
    return m_messages && !m_me.largeAvatar.isEmpty() ? PictureProvider::source(m_messages->account(), m_me.largeAvatar) : avatar();
}

QString OwnProfile::avatar() const
{
    return m_messages ? PictureProvider::source(m_messages->account(), m_me.avatar) : QString();
}

bool OwnProfile::isBirthday(const QString &text)
{
    const QDate date = QDate::fromString(text.trimmed(), u"d/M/yyyy"_s);
    return date.isValid() && date.year() >= 1900 && date < QDate::currentDate();
}

void OwnProfile::save(const QString &name, const QString &birthday, Gender gender, const QString &about)
{
    if (!core() || busy() || !known())
        return;
    const QString account = m_messages->account();
    if (name.trimmed() != m_me.ownName || birthday.trimmed() != m_me.birthday || gender != this->gender())
        m_requests.insert(core()->changeWhoIAm(account, name, birthday, Person::Gender(gender)));
    if (about.trimmed() != m_me.about) {
        m_words = about.trimmed();
        m_requests.insert(core()->changeAboutMe(account, about));
    }
    if (!busy()) {
        emit saved();
        return;
    }
    m_closes = true;
    emit busyChanged();
}

void OwnProfile::setPicture(const QUrl &file)
{
    if (!core() || busy())
        return;
    const QByteArray jpeg = squareJpeg(file.toLocalFile());
    if (jpeg.isEmpty()) {
        emit badPicture();
        return;
    }
    start(core()->changeMyPicture(m_messages->account(), jpeg, SquareSide));
}

void OwnProfile::start(quint64 request)
{
    m_requests.insert(request);
    emit busyChanged();
}

void OwnProfile::usePicture(const QString &id)
{
    if (core() && !busy())
        start(core()->useMyPicture(m_messages->account(), id));
}

void OwnProfile::forgetPicture(const QString &id)
{
    if (core() && !busy())
        start(core()->forgetMyPicture(m_messages->account(), id));
}
