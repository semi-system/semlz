#include "Names.h"

#include <QTextBoundaryFinder>

QString Names::initial(const QString &name)
{
    QTextBoundaryFinder finder(QTextBoundaryFinder::Grapheme, name);
    QString fallback;
    for (qsizetype start = 0, end = finder.toNextBoundary(); end > 0; start = end, end = finder.toNextBoundary()) {
        const QString character = name.sliced(start, end - start);
        const char32_t first = character.toUcs4().value(0);
        if (QChar::isLetterOrNumber(first))
            return character.toUpper();
        if (fallback.isEmpty() && !QChar::isSpace(first))
            fallback = character;
    }
    return fallback;
}

int Names::tint(const QString &name, int count)
{
    quint32 sum = 0;
    for (const QChar character : name)
        sum = sum * 31 + character.unicode();
    return count > 0 ? int(sum % quint32(count)) : 0;
}

QString Names::plain(const QString &text)
{
    QString result;
    for (const QChar character : text.normalized(QString::NormalizationForm_D).toLower()) {
        if (character.category() != QChar::Mark_NonSpacing)
            result.append(character == u'đ' ? QChar(u'd') : character);
    }
    return result;
}
