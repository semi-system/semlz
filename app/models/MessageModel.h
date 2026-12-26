#pragma once

#include "CoreClient.h"
#include "RowModel.h"

#include <QHash>
#include <QPointer>
#include <QSet>
#include <QtQmlIntegration/qqmlintegration.h>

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
    // Whether an answer is still on its way. When it turns false, the view may need more rows.
    Q_PROPERTY(bool loading READ loading NOTIFY loadingChanged)

public:
    enum Role { LocalIdRole = Qt::UserRole, BodyRole, SenderNameRole, TimestampRole, TimeRole,
                OutgoingRole, StateRole, SupportedRole, FirstInGroupRole, LastInGroupRole, DayRole,
                RecalledRole, RevealedRole, RevealableRole };

    explicit MessageModel(CoreClient *core = nullptr, QObject *parent = nullptr);

    QString account() const { return m_account; }
    void setAccount(const QString &account);
    QString conversationKey() const { return m_conversationKey; }
    void setConversationKey(const QString &key);

    bool reading() const { return m_reading; }
    void setReading(bool reading);

    // Spaces around the text are dropped, and nothing is sent if nothing is left.
    Q_INVOKABLE void send(const QString &text);
    Q_INVOKABLE void retry(qint64 localId);

    // Names the open conversation among those of all accounts. Empty if none is open.
    Q_PROPERTY(QString draftName READ draftName NOTIFY conversationKeyChanged)
    QString draftName() const;
    // Unfinished text, kept until the application ends.
    Q_INVOKABLE QString draft(const QString &name) const { return m_drafts.value(name); }
    Q_INVOKABLE void keepDraft(const QString &name, const QString &text);
    Q_INVOKABLE static QString joined(const QString &returned, const QString &typed);
    // Shows what a recalled message said, or hides it again.
    Q_INVOKABLE void reveal(qint64 localId, bool shown);

    bool loading() const { return m_loading != 0; }
    // Both are ignored while loading, and once the respective end has been reached.
    Q_INVOKABLE void loadOlder();
    Q_INVOKABLE void loadNewer();
    // Goes back to the newest rows, however far away they are. False if they are already here.
    Q_INVOKABLE bool showNewest();

    // -1 if the message is not here.
    Q_INVOKABLE int rowOf(qint64 localId) const;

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
    // The text did not even get into the conversation. It has been put before the draft of the
    // conversation it belongs to; whoever shows that draft has to add it.
    void sendFailed(const QString &conversation, const QString &text);
    // Around every update of the rows, for a view that has to stay at the newest message.
    void aboutToUpdate();
    void updated();

private:
    void open();
    void markRead();
    // How a row looks because of its neighbours.
    struct Place
    {
        bool first = true; // of several messages in a row by the same person
        bool last = true;
        bool newDay = true;
        bool operator==(const Place &) const = default;
    };
    Place placeOf(qsizetype row) const;
    void announcePlaces();
    void setLoading(quint64 request);

    QPointer<CoreClient> m_core;
    QList<MessageRow> m_rows;
    QString m_account;
    QString m_conversationKey;
    QHash<qint64, Place> m_places;
    struct Sending
    {
        QString conversation;
        QString text;
    };
    QHash<quint64, Sending> m_sending;
    QHash<QString, QString> m_drafts;
    QSet<qint64> m_revealed;
    bool m_reading = false;
    quint64 m_loading = 0;
    enum class Direction { None, Older, Newer };
    Direction m_direction = Direction::None;
    bool m_changedWhileLoading = false;
    bool m_atOldest = false;
    bool m_atNewest = true;
    bool m_reopened = false;
};
