#pragma once

#include <QString>

// Whether the letters are those of the language with this code, so that nobody needs a translation. Without a doubt only
// for what has letters of its own: a text in plain Latin letters may be Vietnamese that was written without its marks.
bool readsLike(const QString &language, const QString &text);

// Whether a text is surely in another language than this one. For translating many at once, where nobody has looked at each.
bool isForeign(const QString &language, const QString &text);
