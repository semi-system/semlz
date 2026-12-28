#pragma once

#include "CoreClient.h"

#include <QImage>
#include <QObject>
#include <QProcess>
#include <QSizeF>
#include <QTimer>

// The pages of a PDF as pictures, and what is written on them. A process of its own reads the document, because a
// document from a stranger can be made to take over whatever reads it. What comes back is believed no more than the
// document itself. See crates/im-pdf.
class PdfPages : public QObject
{
    Q_OBJECT

public:
    // Locked needs a password. Unsafe: the system does not let us shut the process in, so nothing was read.
    enum State { Closed, Reading, Ready, Unreadable, Locked, Unsafe };
    Q_ENUM(State)

    explicit PdfPages(QObject *parent = nullptr);
    ~PdfPages() override;

    State state() const { return m_state; }
    int count() const { return int(m_sizes.size()); }
    // Its height for each width, or 0.
    double shape(int page) const;

    // Ends with another state. Whatever was open before is closed.
    void open(const QByteArray &document);
    void close();
    // Ends with `drawn`, unless the page is asked for again before, in another width.
    void draw(int page, int width);
    void forget(int page);
    // Ends with `read`. Known words come at once.
    void readWords(int page);

signals:
    void stateChanged();
    // Empty if it cannot be drawn.
    void drawn(int page, const QImage &picture);
    void read(int page, const QList<PictureWord> &words);

private:
    // As the reader wants to be asked.
    enum What : qint32 { Nothing = -1, Picture, Words };
    struct Wish
    {
        qint32 what = Nothing;
        qint32 page = 0;
        qint32 width = 0;
    };

    void become(State state);
    void hear();
    // Whether the beginning of what was heard was used up.
    bool hearSizes();
    bool hearPicture();
    bool hearWords();
    void next();
    void end(State state);

    QProcess *m_reader = nullptr;
    QTimer m_patience;
    QByteArray m_heard;
    State m_state = Closed;
    QList<QSizeF> m_sizes;
    QList<Wish> m_wishes;
    QHash<int, QList<PictureWord>> m_words;
    Wish m_asked;
};
