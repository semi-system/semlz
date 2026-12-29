#pragma once

#include <QtGlobal>

#include <functional>

// Frames per second at most, for what was chosen: 0 is the pace of the display, less than 0 has no limit and
// gives 0. Only that one gets past the display. The ceiling is a little above it, so that a window which
// already keeps time with the display is never held back.
inline double frameCeiling(int chosen, double display)
{
    if (chosen < 0)
        return 0;
    const double rate = display > 0 ? display : 60;
    return chosen == 0 || chosen >= rate ? rate * 1.05 : qMax(chosen, 10);
}

// Call before the application object is created.
void followDisplayRefreshRate();

// Has to be known before the first window, and holds until the application ends.
void drawWithoutLimit();

// From now on every window draws at the pace of the display it is on, and no faster than what was chosen.
void paceWindows(std::function<int()> chosen);
