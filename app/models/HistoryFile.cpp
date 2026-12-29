#include "HistoryFile.h"

#include <QCoreApplication>
#include <QDate>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

void HistoryFile::setMessages(MessageModel *messages)
{
    if (messages == m_messages)
        return;
    m_messages = messages;
    emit messagesChanged();
    if (!core())
        return;
    // The file belongs to the account it was asked for.
    connect(messages, &MessageModel::accountChanged, this, [this] {
        stop();
        end(None);
    });
    connect(core(), &CoreClient::progressed, this, [this](quint64 request) {
        if (request != m_request)
            return;
        m_progress = core()->progress(request);
        emit changed();
    });
    connect(core(), &CoreClient::commandDone, this, [this](quint64 request, int errorCode) {
        if (request != m_request)
            return;
        const bool writing = m_act == Writing;
        if (m_act == Giving)
            end(!errorCode                                   ? Given
                    : errorCode == CoreClient::NotFoundError ? NothingToGive
                    : errorCode == CoreClient::RejectedError ? Refused
                                                             : NotGiven,
                errorCode ? 0 : int(core()->takeSize(request)));
        else if (m_act == Offering)
            end(!errorCode                                     ? Moved
                    : errorCode == CoreClient::NotFoundError    ? NothingToGive
                    : errorCode == CoreClient::TimeoutError     ? NobodyCame
                    : errorCode == CoreClient::UnavailableError ? InTheWay
                                                                : NotMoved,
                errorCode ? 0 : int(core()->takeSize(request)));
        else if (m_act == Fetching && errorCode)
            end(errorCode == CoreClient::RejectedError           ? WrongCode
                    : errorCode == CoreClient::NotFoundError     ? NotFound
                    : errorCode == CoreClient::WrongAccountError ? OtherAccount
                    : errorCode == CoreClient::UnavailableError  ? Unreadable
                                                                 : NotFetched);
        else if (!errorCode)
            end(writing ? Written : TakenIn, int(core()->takeSize(request)));
        else
            end(writing                                          ? NotWritten
                : errorCode == CoreClient::RejectedError         ? WrongPassword
                : errorCode == CoreClient::WrongAccountError     ? OtherAccount
                : errorCode == CoreClient::UnavailableError      ? Unreadable
                                                                 : NotTakenIn);
    });
}

QUrl HistoryFile::suggestedPlace()
{
    const QString name = QCoreApplication::applicationName() + u' ' + QDate::currentDate().toString(u"yyyy-MM-dd"_s) + u".semlz"_s;
    return QUrl::fromLocalFile(QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation) + u'/' + name);
}

void HistoryFile::write(const QUrl &to, const QString &password)
{
    if (core() && m_act == Nothing && isLongEnough(password))
        begin(Writing, core()->backUp(m_messages->account(), to.toLocalFile(), password));
}

void HistoryFile::takeIn(const QUrl &from, const QString &password)
{
    if (core() && m_act == Nothing)
        begin(TakingIn, core()->takeIn(m_messages->account(), from.toLocalFile(), password));
}

void HistoryFile::giveToPhone()
{
    if (core() && m_act == Nothing)
        begin(Giving, core()->backUpForPhone(m_messages->account()));
}

void HistoryFile::offer()
{
    if (!core() || m_act != Nothing)
        return;
    m_code = CoreClient::newMovingCode();
    m_address = CoreClient::ownAddress();
    begin(Offering, core()->offerHistory(m_messages->account(), m_code));
}

void HistoryFile::fetch(const QString &code, const QString &address)
{
    if (core() && m_act == Nothing)
        begin(Fetching, core()->fetchHistory(m_messages->account(), code, address));
}

void HistoryFile::stop()
{
    if (m_act == Nothing || !core())
        return;
    core()->cancel(m_request);
    end(None);
}

void HistoryFile::begin(Act act, quint64 request)
{
    m_act = act;
    m_request = request;
    m_progress = 0;
    m_result = None;
    emit changed();
}

void HistoryFile::end(Result result, int count)
{
    m_act = Nothing;
    m_request = 0;
    m_result = result;
    m_count = count;
    emit changed();
}
