#pragma once

#include <QVariantMap>

#include <QDateTime>

// How days and times are written is up to the language.

// The time today, "Yesterday", the day this year, and with the year before that.
QString listTime(qint64 timestampMs, const QDateTime &now);
// For the line between two days: "Today", or the day of the week with the date, and the year if it is another one.
QString dayText(qint64 timestampMs, const QDateTime &now);
// Of something still to come: "Today at 11:10", or with the day.
QString momentText(qint64 timestampMs, const QDateTime &now);

// For a leaf of a calendar: `month`, `day` and `when` in words.
QVariantMap momentParts(qint64 timestampMs);

QString messageTime(qint64 timestampMs);
