#pragma once

#include <QDateTime>
#include <QString>

// Writes down where the application was when it crashed: the kind of error, and for each function that was running its file and
// the place in it. Nothing of what was in memory, which would be messages and keys. The notes stay on this computer.
void keepCrashNotes(const QString &file, const QString &version);

// Whether the run before this one has crashed. Its notes are moved from `fresh` to `kept`, together with its last `steps`. `since` is when that run began:
// some errors end a program at once, so that only the system can tell of them.
bool takeCrashNotes(const QString &fresh, const QString &kept, const QDateTime &since, const QString &steps = {});

// What the log of Windows says about a crash, in our own form, or nothing if it is about something else.
QString notesFromEvent(const QString &xml, const QString &program);
