#pragma once

#include <QByteArray>
#include <QString>

// The middle of a picture as the service wants it for people and groups. Empty if the file is no picture.
constexpr int SquareSide = 640;
QByteArray squareJpeg(const QString &path);
