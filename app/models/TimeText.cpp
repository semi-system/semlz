#include "TimeText.h"

#include <QTimeZone>

using namespace Qt::StringLiterals;

QString listTime(qint64 timestampMs, const QDateTime &now)
{
    if (timestampMs <= 0)
        return {};
    const QDateTime time = QDateTime::fromMSecsSinceEpoch(timestampMs, now.timeZone());
    const qint64 days = time.date().daysTo(now.date());
    if (days <= 0)
        return time.toString(u"HH:mm"_s);
    if (days == 1)
        return u"Hôm qua"_s;
    return time.toString(time.date().year() == now.date().year() ? u"dd/MM"_s : u"dd/MM/yyyy"_s);
}

QString messageTime(qint64 timestampMs)
{
    return QDateTime::fromMSecsSinceEpoch(timestampMs).toString(u"HH:mm"_s);
}
