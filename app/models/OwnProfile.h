#pragma once

#include "MessageModel.h"

#include <QUrl>

#include <optional>

// What others see of the current account, and changing it.
class OwnProfile : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // False until the service has told.
    Q_PROPERTY(bool known READ known NOTIFY changed)
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(QString name READ name NOTIFY changed)
    Q_PROPERTY(QString birthday READ birthday NOTIFY changed)
    Q_PROPERTY(Gender gender READ gender NOTIFY changed)
    Q_PROPERTY(QString about READ about NOTIFY changed)
    Q_PROPERTY(QString phone READ phone NOTIFY changed)
    // For an Avatar.
    Q_PROPERTY(QString avatar READ avatar NOTIFY changed)
    // The same one, for looking at it.
    Q_PROPERTY(QString largeAvatar READ largeAvatar NOTIFY changed)
    // Those that others see or have seen, the present one first: `id` and `source`, for an Avatar.
    Q_PROPERTY(QVariantList pictures READ pictures NOTIFY picturesChanged)

public:
    enum Gender { Unknown, Male, Female };
    Q_ENUM(Gender)

    using QObject::QObject;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    bool known() const { return !m_me.id.isEmpty(); }
    bool busy() const { return !m_requests.isEmpty(); }
    QString name() const { return m_me.ownName; }
    QString birthday() const { return m_me.birthday; }
    Gender gender() const { return Gender(m_me.gender); }
    QString about() const { return m_me.about; }
    QString phone() const;
    QString avatar() const;
    QString largeAvatar() const;
    QVariantList pictures() const { return m_pictures; }

    // Whether there is such a day, written like 01/02/1990, and it is over.
    Q_INVOKABLE static bool isBirthday(const QString &text);
    // Only asks for what is different. Ends with `saved`, `failed` or `wordsDropped`.
    Q_INVOKABLE void save(const QString &name, const QString &birthday, Gender gender, const QString &about);
    Q_INVOKABLE void setPicture(const QUrl &file);
    // One of `pictures`. The second deletes it for good.
    Q_INVOKABLE void usePicture(const QString &id);
    Q_INVOKABLE void forgetPicture(const QString &id);

signals:
    void messagesChanged();
    void changed();
    void picturesChanged();
    void busyChanged();
    void saved();
    void failed();
    // The service said yes to the words about us, and has the old ones still.
    void wordsDropped();
    void loadingFailed();
    void badPicture();

private:
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }

    QPointer<MessageModel> m_messages;
    void start(quint64 request);

    Person m_me;
    QVariantList m_pictures;
    quint64 m_picturesRequest = 0;
    quint64 m_loading = 0;
    QSet<quint64> m_requests;
    bool m_closes = false; // Something typed was saved, and not only a picture.
    bool m_failed = false;
    std::optional<QString> m_words; // that were asked for
};
