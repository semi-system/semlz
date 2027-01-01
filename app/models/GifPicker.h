#pragma once

#include "MessageModel.h"

#include <QVariantList>

// Moving pictures to choose from. Exists only while the panel is open.
class GifPicker : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    // Where they go.
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // `source` of the one that stands still, `url` of the moving one, and `shape`, the width for each height.
    Q_PROPERTY(QVariantList gifs READ gifs NOTIFY gifsChanged)
    // What people look for: `name`, as the interface speaks, and `words`. Empty until the service has told.
    Q_PROPERTY(QVariantList topics READ topics NOTIFY topicsChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY gifsChanged)
    Q_PROPERTY(bool failed READ failed NOTIFY gifsChanged)

public:
    using QObject::QObject;
    ~GifPicker() override;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QVariantList gifs() const { return m_shown; }
    QVariantList topics() const { return m_topics; }
    bool loading() const { return m_request != 0; }
    bool failed() const { return m_failed; }

    // Without words, the popular ones.
    Q_INVOKABLE void search(const QString &words);
    // Ignored if there are no more, or if they are on their way.
    Q_INVOKABLE void showMore();
    Q_INVOKABLE void send(int place);

signals:
    void messagesChanged();
    void gifsChanged();
    void topicsChanged();

private:
    CoreClient *core() const { return m_messages ? m_messages->core() : nullptr; }
    void load();

    QPointer<MessageModel> m_messages;
    QString m_words;
    QList<GifRef> m_gifs;
    QVariantList m_shown;
    QVariantList m_topics;
    quint64 m_request = 0;
    quint64 m_topicsRequest = 0;
    bool m_more = false;
    bool m_failed = false;
};
