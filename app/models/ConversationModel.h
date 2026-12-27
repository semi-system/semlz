#pragma once

#include "CoreClient.h"
#include "RowModel.h"

#include <QPointer>
#include <QSet>
#include <QTimer>
#include <QVariantList>
#include <QtQmlIntegration/qqmlintegration.h>

// The conversation list of one account: pinned ones first, then the newest.
class ConversationModel : public RowModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Created in main.cpp")
    Q_PROPERTY(QString account READ account WRITE setAccount NOTIFY accountChanged)
    // Changes with every update. Read it to have `titleOf` looked up again.
    // Each with `id`, `name` and `color`.
    Q_PROPERTY(QVariantList labels READ labels NOTIFY labelsChanged)
    // Whether there is a box for conversations that matter less, and how many of those there are unread.
    Q_PROPERTY(bool twoBoxes READ twoBoxes NOTIFY updated)
    Q_PROPERTY(int asideUnread READ asideUnread NOTIFY updated)
    // Empty for all conversations but those aside, "aside", "unread", "hidden", or the id of a label.
    Q_PROPERTY(QString filter READ filter WRITE setFilter NOTIFY filterChanged)
    // Whether someone has shown that they know the digits.
    Q_PROPERTY(bool hiddenOpen READ hiddenOpen NOTIFY updated)
    Q_PROPERTY(int revision READ revision NOTIFY updated)

public:
    enum Role { KeyRole = Qt::UserRole, TitleRole, PreviewRole, TimestampRole, TimeRole, UnreadRole, AvatarRole, PinnedRole, MutedRole, LabelRole, LabelColorRole, MarkedRole, HiddenRole, LifetimeRole, AsideRole };
    enum Silence { NotAtAll, Hour, FourHours, UntilMorning, Always };
    Q_ENUM(Silence)

    explicit ConversationModel(CoreClient *core = nullptr, QObject *parent = nullptr);

    CoreClient *core() const { return m_core; }
    QString account() const { return m_account; }
    void setAccount(const QString &account);

    int revision() const { return m_revision; }
    QVariantList labels() const;
    QString filter() const { return m_filter; }
    void setFilter(const QString &filter);

    bool twoBoxes() const { return m_twoBoxes; }
    int asideUnread() const;
    // For all devices.
    Q_INVOKABLE void setTwoBoxes(bool on);
    Q_INVOKABLE void setAside(const QString &key, bool aside);

    bool hiddenOpen() const { return m_hiddenOpen; }
    // Shows what is hidden if these are the digits for it. Whether they are.
    Q_INVOKABLE bool openHidden(const QString &digits);
    Q_INVOKABLE void closeHidden();
    // Whether nobody may see it right now.
    Q_INVOKABLE bool isCovered(const QString &key) const;
    Q_INVOKABLE bool hasHiddenPin() const;
    // Ends with `pinSaved` or `pinRefused`.
    Q_INVOKABLE void setHiddenPin(const QString &old, const QString &fresh);
    Q_INVOKABLE void setHidden(const QString &key, bool hidden);
    // How many days new messages stay there, or 0 for ever.
    Q_INVOKABLE void setLifetime(const QString &key, int days);
    Q_INVOKABLE int lifetimeOf(const QString &key) const;

    Q_INVOKABLE void setPinned(const QString &key, bool pinned);
    // Shows it as unread until it is opened, or as read.
    Q_INVOKABLE void setUnread(const QString &key, bool unread);
    // Removes its messages from this machine only.
    Q_INVOKABLE void clear(const QString &key);
    // A new label if `id` is 0.
    Q_INVOKABLE void saveLabel(qint64 id, const QString &name, const QString &color);
    Q_INVOKABLE void removeLabel(qint64 id);
    Q_INVOKABLE void mute(const QString &key, Silence silence);
    // Seconds for the core.
    static qint64 lengthOf(Silence silence, const QDateTime &now);
    // 0 takes the label away.
    Q_INVOKABLE void setLabel(const QString &key, qint64 label);

    // Empty for an unknown key as well as for a conversation without a name.
    Q_INVOKABLE QString titleOf(const QString &key) const;
    Q_INVOKABLE bool isPinned(const QString &key) const;
    Q_INVOKABLE bool isMuted(const QString &key) const;
    // For an Avatar. Empty if there is no picture.
    Q_INVOKABLE QString avatarOf(const QString &key) const;
    // Whatever the filter, but without those that are covered.
    QStringList allKeys() const;

    void setRows(const QList<ConversationRow> &rows);
    void setLabels(const QList<LabelRow> &labels);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

signals:
    void accountChanged();
    void updated();
    void labelsChanged();
    void filterChanged();
    // The server did not accept a change.
    void changeFailed();
    void lifetimeRefused();
    void pinSaved();
    void pinRefused(bool wrong);

private:
    void refresh();
    void show();
    void ask(quint64 request);

    QPointer<CoreClient> m_core;
    QList<ConversationRow> m_all;
    QList<ConversationRow> m_rows; // those that pass the filter
    QList<LabelRow> m_labels;
    QString m_filter;
    QSet<quint64> m_asked;
    QSet<quint64> m_lifetimes;
    quint64 m_pinRequest = 0;
    bool m_hiddenOpen = false;
    bool m_twoBoxes = false;
    QTimer m_silenceEnds;
    QString m_account;
    int m_revision = 0;
};
