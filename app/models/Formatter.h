#pragma once

#include "Looks.h"

#include <QColor>
#include <QPointer>
#include <QQuickTextDocument>
#include <QSyntaxHighlighter>
#include <QtQmlIntegration/qqmlintegration.h>

// Lets parts of a text look different while it is being written. The text itself stays plain, so that
// input methods, pasting and drafts are not concerned.
class Formatter : public QSyntaxHighlighter
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QQuickTextDocument *of READ of WRITE setOf NOTIFY ofChanged REQUIRED)
    Q_PROPERTY(int selectionStart MEMBER m_from WRITE setFrom NOTIFY changed)
    Q_PROPERTY(int selectionEnd MEMBER m_to WRITE setTo NOTIFY changed)
    // Of what is selected, or of what will be written next.
    Q_PROPERTY(bool bold READ bold NOTIFY changed)
    Q_PROPERTY(bool italic READ italic NOTIFY changed)
    Q_PROPERTY(bool underline READ underline NOTIFY changed)
    Q_PROPERTY(bool strike READ strike NOTIFY changed)
    // As #rrggbb, or empty.
    Q_PROPERTY(QString color READ color NOTIFY changed)
    Q_PROPERTY(int size READ size NOTIFY changed)
    Q_PROPERTY(QStringList colors READ colors CONSTANT)
    // In pixels, of plain text.
    Q_PROPERTY(int pixelSize MEMBER m_pixelSize NOTIFY changed)
    // Whose names were chosen after an @. They look as they will in the message, unlike an @ that calls nobody.
    Q_PROPERTY(QVariantList people MEMBER m_people WRITE setPeople NOTIFY changed)
    Q_PROPERTY(QColor nameColor MEMBER m_nameColor WRITE setNameColor NOTIFY changed)

public:
    enum What { Bold = Look::Bold, Italic = Look::Italic, Underline = Look::Underline, Strike = Look::Strike };
    Q_ENUM(What)

    explicit Formatter(QObject *parent = nullptr);
    ~Formatter() override;

    QQuickTextDocument *of() const { return m_of; }
    void setOf(QQuickTextDocument *of);
    void setFrom(int from);
    void setTo(int to);
    void setPeople(const QVariantList &people);
    void setNameColor(const QColor &color);
    bool bold() const { return current().flags & Look::Bold; }
    bool italic() const { return current().flags & Look::Italic; }
    bool underline() const { return current().flags & Look::Underline; }
    bool strike() const { return current().flags & Look::Strike; }
    QString color() const;
    int size() const { return current().size; }
    static QStringList colors();

    Q_INVOKABLE void toggle(What what);
    // The same one again takes it away.
    Q_INVOKABLE void setColor(const QString &color);
    Q_INVOKABLE void setSize(int size);
    // For MessageModel.send: each with `start`, `length` and `look`.
    Q_INVOKABLE QVariantList styles() const;
    // The next text begins plain.
    Q_INVOKABLE void reset();

signals:
    void ofChanged();
    void changed();

protected:
    void highlightBlock(const QString &text) override;

private:
    Look current() const;
    void edited();
    template<typename Change>
    void apply(Change change);

    QPointer<QQuickTextDocument> m_of;
    QString m_text;
    QList<Look> m_looks; // one for each letter of it
    int m_from = 0;
    int m_to = 0;
    int m_pixelSize = 15;
    QVariantList m_people;
    QColor m_nameColor;
    // Chosen while nothing is selected.
    Look m_next;
    bool m_hasNext = false;
};
