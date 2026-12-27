#pragma once

#include <QIcon>
#include <QPixmap>

// Drawn here, so that it can carry a mark for unread messages.
QIcon appIcon(bool unread = false);
// One size of it, square.
QPixmap appIconPicture(int size, bool unread);
