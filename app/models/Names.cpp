#include "Names.h"

#include <QGuiApplication>
#include <QPainter>
#include <QTextBoundaryFinder>

QString Names::initial(const QString &name)
{
    QTextBoundaryFinder finder(QTextBoundaryFinder::Grapheme, name);
    QString fallback;
    for (qsizetype start = 0, end = finder.toNextBoundary(); end > 0; start = end, end = finder.toNextBoundary()) {
        const QString character = name.sliced(start, end - start);
        const char32_t first = character.toUcs4().value(0);
        if (QChar::isLetterOrNumber(first))
            return character.toUpper();
        if (fallback.isEmpty() && !QChar::isSpace(first))
            fallback = character;
    }
    return fallback;
}

int Names::tint(const QString &name, int count)
{
    quint32 sum = 0;
    for (const QChar character : name)
        sum = sum * 31 + character.unicode();
    return count > 0 ? int(sum % quint32(count)) : 0;
}

QString Names::plain(const QString &text)
{
    QString result;
    for (const QChar character : text.normalized(QString::NormalizationForm_D).toLower()) {
        if (character.category() != QChar::Mark_NonSpacing)
            result.append(character == u'đ' ? QChar(u'd') : character);
    }
    return result;
}

QImage Names::face(const QString &name, int side)
{
    // As in Theme.qml.
    static const QColor tints[]{0xb4552d, 0x5a7d2a, 0x23788a, 0x4763b8, 0x8a4fa3, 0xa8456b};
    QImage picture(side, side, QImage::Format_ARGB32_Premultiplied);
    picture.fill(Qt::transparent);
    QPainter painter(&picture);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(Qt::NoPen);
    painter.setBrush(tints[tint(name, int(std::size(tints)))]);
    painter.drawEllipse(picture.rect());
    QFont font = QGuiApplication::font();
    font.setPixelSize(side * 2 / 5);
    font.setWeight(QFont::DemiBold);
    painter.setFont(font);
    painter.setPen(Qt::white);
    painter.drawText(picture.rect(), Qt::AlignCenter, initial(name));
    return picture;
}
