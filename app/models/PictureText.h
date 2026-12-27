#pragma once

#include "MessageModel.h"

#include <QHash>
#include <QVariantList>

// What is written in a picture that somebody looks at, and what they have marked of it. All places are in parts of
// the width and height of the picture, so that they hold at every size.
class PictureText : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // As the models give it. It is read at once, and those that were read before are kept as long as this is there.
    Q_PROPERTY(QString source READ source WRITE setSource NOTIFY sourceChanged)
    Q_PROPERTY(bool hasWords READ hasWords NOTIFY wordsChanged)
    // One rectangle for each line of which something is marked.
    Q_PROPERTY(QVariantList picked READ picked NOTIFY pickedChanged)

public:
    using QObject::QObject;
    ~PictureText() override;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    QString source() const { return m_source; }
    void setSource(const QString &source);
    bool hasWords() const { return !words().isEmpty(); }
    QVariantList picked() const;
    // What is marked, with line breaks.
    Q_INVOKABLE QString text() const;

    Q_INVOKABLE bool isWord(const QPointF &place) const { return at(place) >= 0; }
    Q_INVOKABLE bool isPicked(const QPointF &place) const;
    // Marks what lies between two places, whole words at a time.
    Q_INVOKABLE void begin(const QPointF &place);
    Q_INVOKABLE void extend(const QPointF &place);
    Q_INVOKABLE void pickWord(const QPointF &place);
    Q_INVOKABLE void pickAll();
    Q_INVOKABLE void clear();
    Q_INVOKABLE void copy() const;

signals:
    void messagesChanged();
    void sourceChanged();
    void wordsChanged();
    void pickedChanged();

private:
    QList<PictureWord> words() const { return m_known.value(m_source); }
    qsizetype at(const QPointF &place) const;
    qsizetype nearest(const QPointF &place) const;
    void pick(qsizetype from, qsizetype to);

    QPointer<MessageModel> m_messages;
    QString m_source;
    QHash<QString, QList<PictureWord>> m_known;
    quint64 m_request = 0;
    // The first and the last word, in whatever order they were marked, or -1.
    qsizetype m_from = -1;
    qsizetype m_to = -1;
};
