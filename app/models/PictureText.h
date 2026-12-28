#pragma once

#include "MessageModel.h"
#include "PdfReader.h"

#include <QHash>
#include <QVariantList>

// What is written in a picture that somebody looks at, and what they have marked of it. All places are in parts of
// the width and height of the picture, so that they hold at every size.
class PictureText : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages READ messages WRITE setMessages NOTIFY messagesChanged REQUIRED)
    // Whether every picture is read at once. Otherwise only with `read`.
    Q_PROPERTY(bool automatic READ automatic WRITE setAutomatic NOTIFY automaticChanged)
    // For a page of a document, whose `source` is "page " and its number, from 0.
    Q_PROPERTY(PdfReader *reader READ reader WRITE setReader NOTIFY readerChanged)
    // As the models give it. Those that were read before are kept as long as this is there.
    Q_PROPERTY(QString source READ source WRITE setSource NOTIFY sourceChanged)
    Q_PROPERTY(bool hasWords READ hasWords NOTIFY wordsChanged)
    // Whether it has been read, with or without success, or is being read.
    Q_PROPERTY(bool isRead READ isRead NOTIFY wordsChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY wordsChanged)
    // One rectangle for each line of which something is marked.
    Q_PROPERTY(QVariantList picked READ picked NOTIFY pickedChanged)

public:
    using QObject::QObject;
    ~PictureText() override;

    MessageModel *messages() const { return m_messages; }
    void setMessages(MessageModel *messages);
    PdfReader *reader() const { return m_reader; }
    void setReader(PdfReader *reader);
    bool automatic() const { return m_automatic; }
    void setAutomatic(bool automatic);
    QString source() const { return m_source; }
    void setSource(const QString &source);
    bool hasWords() const { return !words().isEmpty(); }
    bool isRead() const { return m_known.contains(m_source); }
    bool busy() const { return m_request != 0; }
    QVariantList picked() const;
    Q_INVOKABLE void read();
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
    void readerChanged();
    void automaticChanged();
    void sourceChanged();
    void wordsChanged();
    void pickedChanged();

private:
    QList<PictureWord> words() const { return m_known.value(m_source); }
    qsizetype at(const QPointF &place) const;
    qsizetype nearest(const QPointF &place) const;
    void pick(qsizetype from, qsizetype to);

    QPointer<MessageModel> m_messages;
    QPointer<PdfReader> m_reader;
    bool m_automatic = false;
    QString m_source;
    QHash<QString, QList<PictureWord>> m_known;
    quint64 m_request = 0;
    // The first and the last word, in whatever order they were marked, or -1.
    qsizetype m_from = -1;
    qsizetype m_to = -1;
};
