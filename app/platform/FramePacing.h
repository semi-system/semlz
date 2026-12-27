#pragma once

#include <functional>

// Draws at the refresh rate of whichever display the window is on.
// Call before the application object is created.
void followDisplayRefreshRate();

class QQuickWindow;

// Draws no more frames per second than the function says, which is asked from another thread; 0 leaves
// the pace to the display.
void limitFrameRate(QQuickWindow *window, std::function<int()> framesPerSecond);
