#include "LinkDoubt.h"

#include <QSet>
#include <QUrl>

#include <algorithm>

using namespace Qt::StringLiterals;

QString serverOf(const QString &url)
{
    return QUrl(url).host(QUrl::FullyEncoded);
}

LinkDoubt doubtAbout(const QString &url)
{
    const QUrl address(url);
    // https://bank.vn@example.com leads to example.com.
    if (!address.userInfo().isEmpty())
        return LinkDoubt::Disguised;
    const QString server = address.host(QUrl::FullyEncoded);
    const QStringList parts = server.split(u'.');
    // Names with other letters than a to z are written like this. Vietnamese ones exist, but hardly anybody uses them.
    if (std::ranges::any_of(parts, [](const QString &part) { return part.startsWith(u"xn--"); }))
        return LinkDoubt::Letters;
    // QUrl writes all forms of such an address like 10.0.0.1. No name ends with digits.
    if (server.contains(u':') || (!parts.last().isEmpty() && std::ranges::all_of(parts.last(), [](QChar sign) { return sign.isDigit(); })))
        return LinkDoubt::Numbers;
    static const QSet<QString> programs{u"exe"_s, u"msi"_s, u"scr"_s, u"bat"_s, u"cmd"_s, u"pif"_s, u"vbs"_s, u"jse"_s, u"wsf"_s,
                                        u"ps1"_s, u"hta"_s, u"lnk"_s, u"reg"_s, u"jar"_s, u"apk"_s, u"dmg"_s, u"pkg"_s, u"deb"_s, u"iso"_s, u"img"_s};
    const QString file = address.fileName().toLower();
    if (const qsizetype dot = file.lastIndexOf(u'.'); dot > 0 && programs.contains(file.sliced(dot + 1)))
        return LinkDoubt::Program;
    return LinkDoubt::None;
}
