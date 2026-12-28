#pragma once

#include <QList>
#include <QStringList>

// Faces that are written as signs, such as :)) for a grin with sunglasses.
struct Face
{
    qsizetype start;
    qsizetype length;
    QString picture;
};

// All of the service's codes, in the order in which they are offered.
QStringList faceCodes();
// The picture for one of the service's codes, or empty.
QString faceOf(const QString &code);
// Those in a text. As in the official clients, they stand on their own between spaces, or next to each other.
QList<Face> facesIn(const QString &text);
// The text with pictures in their place.
QString withFaces(const QString &text);
