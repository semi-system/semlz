#pragma once

#include "ConversationModel.h"

#include <QTimer>
#include <QVariantList>

// Messages that contain what is being typed. Looks a moment after the last letter.
class SearchModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    // For the account and the names.
    Q_PROPERTY(ConversationModel *conversations MEMBER m_conversations REQUIRED)
    Q_PROPERTY(QString words READ words WRITE setWords NOTIFY wordsChanged)
    // The conversation to look in, or empty for all.
    Q_PROPERTY(QString within READ within WRITE setWithin NOTIFY withinChanged)
    // `key`, `localId`, `title`, `avatar`, `text` with the words in bold, and `time`; the newest first.
    Q_PROPERTY(QVariantList hits READ hits NOTIFY hitsChanged)
    Q_PROPERTY(bool searching READ searching NOTIFY hitsChanged)

public:
    explicit SearchModel(QObject *parent = nullptr);
    ~SearchModel() override;

    QString words() const { return m_words; }
    void setWords(const QString &words);
    QString within() const { return m_within; }
    void setWithin(const QString &key);
    QVariantList hits() const { return m_hits; }
    bool searching() const { return m_later.isActive() || m_request != 0; }

    // Escaped text in which the words are bold, starting near the first of them.
    static QString marked(const QString &text, const QString &words);

signals:
    void wordsChanged();
    void withinChanged();
    void hitsChanged();

private:
    void look();
    void show(quint64 request);

    QPointer<ConversationModel> m_conversations;
    QTimer m_later;
    QString m_words;
    QString m_within;
    QVariantList m_hits;
    quint64 m_request = 0;
    QMetaObject::Connection m_answers;
};
