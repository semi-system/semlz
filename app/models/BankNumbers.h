#pragma once

#include <QList>
#include <QString>

// An account at a bank that somebody has written into a text.
struct BankNumber
{
    qsizetype start = 0;
    qsizetype length = 0;
    QString number; // without what groups the digits
    QString bin;    // names the bank between banks, or empty if it is not certain which one is meant

    bool operator==(const BankNumber &) const = default;
};

// In their order. Money may follow, so what could be something else is left out, and a bank is only named if nothing
// speaks for another one.
QList<BankNumber> bankNumbersIn(const QString &text);
// Of a number between banks, or empty.
QString bankName(const QString &bin);
