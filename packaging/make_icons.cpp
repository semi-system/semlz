// Draws the application's icon into files. Used by tools/make_icons.py.
#include "AppIcon.h"

#include <QDir>
#include <QGuiApplication>
#include <QPixmap>

using namespace Qt::StringLiterals;

int main(int argc, char *argv[])
{
    QGuiApplication app(argc, argv);
    const QDir folder(app.arguments().value(1));
    for (const int size : {16, 24, 32, 48, 64, 128, 256, 512}) {
        if (!appIconPicture(size, false).save(folder.filePath(QString::number(size) + u".png"_s)))
            return 1;
    }
    return 0;
}
