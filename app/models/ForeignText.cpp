#include "ForeignText.h"

#include <QRegularExpression>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

// Those of Vietnamese that no other language of the service has: the letters with two marks, and the four with a breve, a bar
// or a horn.
bool isVietnamese(QChar c)
{
    const char16_t letter = c.unicode();
    return (letter >= 0x1EA0 && letter <= 0x1EF9) || letter == 0x0102 || letter == 0x0103 || letter == 0x0110 || letter == 0x0111
        || letter == 0x01A0 || letter == 0x01A1 || letter == 0x01AF || letter == 0x01B0;
}

bool isOfAnotherScript(QChar c)
{
    return c.unicode() >= 0x1100 && c.isLetter() && !isVietnamese(c);
}

} // namespace

bool readsLike(const QString &language, const QString &text)
{
    const bool vietnamese = std::ranges::any_of(text, isVietnamese);
    if (language.startsWith(u"vi"))
        return vietnamese;
    return !vietnamese && std::ranges::none_of(text, [](QChar c) { return c.unicode() >= 0x1100 && c.isLetter(); });
}

bool isForeign(const QString &language, const QString &text)
{
    if (readsLike(language, text))
        return false;
    if (!language.startsWith(u"vi") || std::ranges::any_of(text, isOfAnotherScript))
        return true;
    // Vietnamese without its marks: every word is one syllable, and only these are possible.
    static const QRegularExpression syllable(
        u"^(ngh|ng|nh|gh|gi|kh|ph|th|tr|ch|qu|[bcdghklmnpqrstvx])?"
        "(uye|uya|uyu|oai|oay|oeo|uay|uoi|uou|ieu|yeu|[aeiouy]|a[iouy]|e[ou]|i[aeu]|o[aei]|u[aeiouy]|ye)"
        "(ch|nh|ng|[cmnpt])?$"_s);
    static const QRegularExpression notInAWord(u"[^\\p{L}']+"_s);
    int all = 0, strange = 0;
    for (const QString &part : text.toLower().split(QRegularExpression(u"\\s+"_s), Qt::SkipEmptyParts)) {
        if (part.contains(u"://") || part.contains(u'@'))
            continue;
        for (const QString &word : part.split(notInAWord, Qt::SkipEmptyParts)) {
            // Shorter ones, and those without a vowel, are what people shorten in every language.
            if (word.size() < 2 || std::ranges::none_of(word, [](QChar c) { return u"aeiouy"_s.contains(c); }))
                continue;
            ++all;
            strange += !syllable.match(word).hasMatch();
        }
    }
    return strange * 2 > all;
}
