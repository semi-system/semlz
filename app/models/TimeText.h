#pragma once

#include <QVariantMap>

#include <QDateTime>

inline const QString RecalledText = QStringLiteral("Tin nhắn đã được thu hồi");

// "14:05" today, "Hôm qua", "26/12" this year, "26/12/2025" before that.
QString listTime(qint64 timestampMs, const QDateTime &now);
// For the line between two days: "Hôm nay", "Thứ hai, 21/12", with the year if it is another one.
QString dayText(qint64 timestampMs, const QDateTime &now);
// Of something still to come: "Hôm nay lúc 11:10", or with the day.
QString momentText(qint64 timestampMs, const QDateTime &now);

// For a leaf of a calendar: `month`, `day` and `when` in words.
QVariantMap momentParts(qint64 timestampMs);

// "14:05"
QString messageTime(qint64 timestampMs);
