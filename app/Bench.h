#pragma once

#include <QString>

#include <functional>

class ConversationModel;
class MessageModel;
class QQuickWindow;

// Drives the real window through fixed scenarios and writes the figures that
// bench/measure.py compares with bench/budgets.json, then quits the application.
// `destroyInterface` must delete the window and everything that belongs to it.
void startBench(QQuickWindow *window, ConversationModel &conversations, MessageModel &messages,
                const QString &outputFile, std::function<void()> destroyInterface);
