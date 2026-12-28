#pragma once

#include "MessageModel.h"
#include "PdfPages.h"

#include <QTemporaryDir>

// A PDF from a message, for looking at it without another program.
class PdfReader : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(MessageModel *messages MEMBER m_messages NOTIFY sourceChanged REQUIRED)
    Q_PROPERTY(QString url MEMBER m_url NOTIFY sourceChanged REQUIRED)
    Q_PROPERTY(QString name MEMBER m_name NOTIFY sourceChanged REQUIRED)
    Q_PROPERTY(bool loading READ loading NOTIFY changed)
    Q_PROPERTY(int count READ count NOTIFY changed)
    // The key of what to say instead of pages, or empty.
    Q_PROPERTY(QString trouble READ trouble NOTIFY changed)
    // Everything that is written in it is being collected.
    Q_PROPERTY(bool saving READ saving NOTIFY savingChanged)

public:
    explicit PdfReader(QObject *parent = nullptr);
    ~PdfReader() override;

    PdfPages &pages() { return m_pages; }
    bool loading() const { return m_request != 0 || m_pages.state() == PdfPages::Reading; }
    int count() const { return m_pages.count(); }
    QString trouble() const;
    bool saving() const { return m_missing > 0; }
    Q_INVOKABLE double shape(int page) const { return m_pages.shape(page); }
    // As a file where downloads go. Ends with `textSaved` or `textFailed`.
    Q_INVOKABLE void saveText();

signals:
    void sourceChanged();
    void changed();
    void savingChanged();
    void textSaved(const QString &path);
    void textFailed(const QString &why);

private:
    void load();
    void writeText();

    QPointer<MessageModel> m_messages;
    QString m_url;
    QString m_name;
    PdfPages m_pages;
    QTemporaryDir m_folder;
    quint64 m_request = 0;
    bool m_failed = false;
    QStringList m_texts;
    int m_missing = 0;
};
