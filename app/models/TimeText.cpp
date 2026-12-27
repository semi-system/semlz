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

QString dayText(qint64 timestampMs, const QDateTime &now)
{
    static constexpr const char16_t *names[] = {u"Thứ hai", u"Thứ ba",  u"Thứ tư", u"Thứ năm",
                                                u"Thứ sáu", u"Thứ bảy", u"Chủ nhật"};
    const QDate day = QDateTime::fromMSecsSinceEpoch(timestampMs, now.timeZone()).date();
    const qint64 ago = day.daysTo(now.date());
    if (ago == 0)
        return u"Hôm nay"_s;
    if (ago == 1)
        return u"Hôm qua"_s;
    return QString::fromUtf16(names[day.dayOfWeek() - 1]) + u", "_s
        + day.toString(day.year() == now.date().year() ? u"dd/MM"_s : u"dd/MM/yyyy"_s);
}

QString momentText(qint64 timestampMs, const QDateTime &now)
{
    const QDateTime time = QDateTime::fromMSecsSinceEpoch(timestampMs, now.timeZone());
    const bool tomorrow = now.date().daysTo(time.date()) == 1;
    return (tomorrow ? u"Ngày mai"_s : dayText(timestampMs, now)) + time.toString(u" 'lúc' H:mm"_s);
}

QVariantMap momentParts(qint64 timestampMs)
{
    const QDate day = QDateTime::fromMSecsSinceEpoch(timestampMs).date();
    return {{u"month"_s, u"TH%1"_s.arg(day.month())},
            {u"day"_s, QString::number(day.day())},
            {u"when"_s, momentText(timestampMs, QDateTime::currentDateTime())}};
}

QString messageTime(qint64 timestampMs)
{
    return QDateTime::fromMSecsSinceEpoch(timestampMs).toString(u"HH:mm"_s);
}
