#pragma once

#include "CoreClient.h"

// How each letter of a text looks. A letter takes one of these, so that changing the text only means
// moving them along.
struct Look
{
    enum Flag : quint8 { Bold = 1, Italic = 2, Underline = 4, Strike = 8 };
    quint8 flags = 0;
    quint8 color = 0; // A place in `colors`, from 1, or 0 for none.
    qint8 size = 0;   // 1 large, 2 very large, -1 small.

    bool isPlain() const { return !flags && !color && !size; }
    bool operator==(const Look &) const = default;

    // Those that the service offers. Others from strangers could make a text unreadable.
    static const QStringList &colors();
};

// One for each letter of a text of this length.
QList<Look> looksOf(const QList<Style> &styles, qsizetype length);
QList<Style> stylesOf(const QList<Look> &looks);
struct WebLink
{
    qsizetype start = 0;
    qsizetype length = 0;
    QString url; // with http: or https:, person: and the id of someone who is named, or bank: as in styledText
};
// Addresses of pages in a text, in their order.
QList<WebLink> linksIn(const QString &text);
// Where those are named in a text whose names were chosen while writing it: each of `people` with `id` and `name`. A name counts
// only as long as it stands there as it was chosen. The same person may be named several times.
QList<Mention> mentionsIn(const QString &text, const QVariantList &people);
// For an element that shows Qt's small set of tags. Numbers of accounts lead to bank:<bank>:<number>, where <bank> is the
// number of the bank between banks, or empty if it is not certain, and those of phones to phone:<number>. Empty if there is nothing special about the text.
QString styledText(const QString &text, const QList<Mention> &mentions, const QList<Style> &styles);
