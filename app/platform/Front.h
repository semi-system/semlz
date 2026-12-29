#pragma once

class QWindow;

// Shows a window that somebody has asked for, in front of all others and as large as it was. `show` would make it small again,
// and Windows lets nobody but the program in use come to the front by itself: a click on a notification belongs to the system.
void bringToFront(QWindow *window);
