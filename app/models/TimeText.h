#pragma once

#include <QDateTime>

// "14:05" today, "Hôm qua", "26/12" this year, "26/12/2025" before that.
QString listTime(qint64 timestampMs, const QDateTime &now);
// "14:05"
QString messageTime(qint64 timestampMs);
