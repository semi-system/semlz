#include "TimeText.h"

#include "Language.h"

#include <QTimeZone>

using namespace Qt::StringLiterals;

// `format` names one of the language's formats.
static QString written(const QDateTime &time, const QString &format)
{
    return Language::instance().locale().toString(time, words(u"time.format."_s + format));
}

QString listTime(qint64 timestampMs, const QDateTime &now)
{
    if (timestampMs <= 0)
        return {};
    const QDateTime time = QDateTime::fromMSecsSinceEpoch(timestampMs, now.timeZone());
    const qint64 days = time.date().daysTo(now.date());
    if (days <= 0)
        return written(time, u"clock"_s);
    if (days == 1)
        return words(u"time.yesterday"_s);
    return written(time, time.date().year() == now.date().year() ? u"day"_s : u"dayAndYear"_s);
}

QString dayText(qint64 timestampMs, const QDateTime &now)
{
    const QDateTime time = QDateTime::fromMSecsSinceEpoch(timestampMs, now.timeZone());
    const qint64 ago = time.date().daysTo(now.date());
    if (ago == 0)
        return words(u"time.today"_s);
    if (ago == 1)
        return words(u"time.yesterday"_s);
    if (ago == -1)
        return words(u"time.tomorrow"_s);
    return written(time, time.date().year() == now.date().year() ? u"weekday"_s : u"weekdayAndYear"_s);
}

QString momentText(qint64 timestampMs, const QDateTime &now)
{
    const QDateTime time = QDateTime::fromMSecsSinceEpoch(timestampMs, now.timeZone());
    return words(u"time.at"_s, {{u"day"_s, dayText(timestampMs, now)}, {u"time"_s, written(time, u"clock"_s)}});
}

QVariantMap momentParts(qint64 timestampMs)
{
    const QDateTime time = QDateTime::fromMSecsSinceEpoch(timestampMs);
    return {{u"month"_s, written(time, u"month"_s).toUpper()},
            {u"day"_s, QString::number(time.date().day())},
            {u"when"_s, momentText(timestampMs, QDateTime::currentDateTime())}};
}

QString messageTime(qint64 timestampMs)
{
    return written(QDateTime::fromMSecsSinceEpoch(timestampMs), u"clock"_s);
}
