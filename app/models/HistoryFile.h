#pragma once

#include "MessageModel.h"

#include <QUrl>

// Keeps the history of the account in a file that opens with a password, takes one in, hands it to the phone, or moves it to
// another computer in the same network.
class HistoryFile : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    Q_PROPERTY(Act act READ act NOTIFY changed)
    // From 0 to 1.
    Q_PROPERTY(qreal progress READ progress NOTIFY changed)
    // How the last one ended, and how many messages are in its file.
    Q_PROPERTY(Result result READ result NOTIFY changed)
    Q_PROPERTY(int count READ count NOTIFY changed)
    // What has to be typed into the other computer, and where it finds this one. Empty unless it can come now.
    Q_PROPERTY(QString code READ code NOTIFY changed)
    Q_PROPERTY(QString address READ address NOTIFY changed)

public:
    enum Act { Nothing, Writing, TakingIn, Giving, Offering, Fetching };
    Q_ENUM(Act)
    enum Result { None, Written, TakenIn, WrongPassword, OtherAccount, Unreadable, NotWritten, NotTakenIn, Given, NothingToGive, Refused, NotGiven,
                  Moved, NobodyCame, InTheWay, NotMoved, WrongCode, NotFound, NotFetched };
    Q_ENUM(Result)
    static constexpr int ShortestPassword = 8;

    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    Act act() const { return m_act; }
    qreal progress() const { return m_progress; }
    Result result() const { return m_result; }
    int count() const { return m_count; }
    // A fifth is for writing it here.
    QString code() const { return m_act == Offering && m_progress >= 0.2 ? m_code : QString(); }
    QString address() const { return m_address; }

    Q_INVOKABLE static bool isLongEnough(const QString &password) { return password.size() >= ShortestPassword; }
    // Where a new one could be written.
    Q_INVOKABLE static QUrl suggestedPlace();
    Q_INVOKABLE void write(const QUrl &to, const QString &password);
    Q_INVOKABLE void takeIn(const QUrl &from, const QString &password);
    Q_INVOKABLE void giveToPhone();
    // Gives everything to the one other computer that says the code.
    Q_INVOKABLE void offer();
    // `address` can be empty. It helps if the other computer is not found.
    Q_INVOKABLE void fetch(const QString &code, const QString &address);
    // What has been taken in stays.
    Q_INVOKABLE void stop();

signals:
    void messagesChanged();
    void changed();

private:
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }
    void begin(Act act, quint64 request);
    void end(Result result, int count = 0);

    QPointer<MessageModel> m_messages;
    Act m_act = Nothing;
    qreal m_progress = 0;
    Result m_result = None;
    int m_count = 0;
    quint64 m_request = 0;
    QString m_code;
    QString m_address;
};
