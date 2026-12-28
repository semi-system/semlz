#include "PdfPages.h"

#include <QBuffer>
#include <QPainter>
#include <QPdfWriter>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

class PdfTest : public QObject
{
    Q_OBJECT

    static QByteArray document(const QList<QColor> &pages)
    {
        QByteArray bytes;
        QBuffer buffer(&bytes);
        buffer.open(QIODevice::WriteOnly);
        QPdfWriter writer(&buffer);
        writer.setPageSize(QPageSize(QSizeF(100, 150), QPageSize::Millimeter));
        writer.setPageMargins({});
        QPainter painter(&writer);
        for (qsizetype n = 0; n < pages.size(); ++n) {
            if (n > 0)
                writer.newPage();
            painter.fillRect(0, 0, writer.width(), writer.height() / 2, pages[n]);
        }
        painter.end();
        return bytes;
    }

    // Made by hand, because not every system has a font for tests.
    static QByteArray letters()
    {
        const QByteArray said = "BT /F1 20 Tf 20 200 Td (Hello wide world) Tj 0 -40 Td (second line) Tj ET";
        const QByteArrayList objects{"<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1>>",
                                     "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>",
                                     "<</Length " + QByteArray::number(said.size()) + ">>stream\n" + said + "\nendstream",
                                     "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>"};
        QByteArray whole = "%PDF-1.4\n", places;
        for (qsizetype n = 0; n < objects.size(); ++n) {
            places += QByteArray::number(whole.size()).rightJustified(10, '0') + " 00000 n \n";
            whole += QByteArray::number(n + 1) + " 0 obj" + objects[n] + "endobj\n";
        }
        const QByteArray table = QByteArray::number(whole.size());
        return whole + "xref\n0 6\n0000000000 65535 f \n" + places + "trailer<</Size 6/Root 1 0 R>>\nstartxref\n" + table + "\n%%EOF";
    }

private slots:
    void pagesBecomePictures()
    {
        PdfPages pages;
        pages.open(document({Qt::red, Qt::blue, Qt::green}));
        QCOMPARE(pages.state(), PdfPages::Reading);
        QTRY_COMPARE(pages.state(), PdfPages::Ready);
        QCOMPARE(pages.count(), 3);
        QVERIFY(qAbs(pages.shape(0) - 1.5) < 0.01);
        QSignalSpy drawn(&pages, &PdfPages::drawn);
        pages.draw(1, 200);
        QTRY_COMPARE(drawn.size(), 1);
        const QImage picture = drawn[0][1].value<QImage>();
        QCOMPARE(drawn[0][0].toInt(), 1);
        QCOMPARE(picture.width(), 200);
        QVERIFY(qAbs(picture.height() - 300) <= 2);
        QCOMPARE(picture.pixelColor(100, 50), QColor(Qt::blue));
        QCOMPARE(picture.pixelColor(190, 290), QColor(Qt::white));
        // Many at once: only the latest of each page counts, and all of them come.
        drawn.clear();
        for (int width = 100; width < 110; ++width)
            for (int page = 0; page < 3; ++page)
                pages.draw(page, width);
        QTRY_VERIFY(drawn.size() >= 3);
        QTest::qWait(100);
        QVERIFY(drawn.size() <= 4);
        pages.close();
        QCOMPARE(pages.count(), 0);
    }

    void whatIsWrittenIsTold()
    {
        PdfPages pages;
        pages.open(letters());
        QTRY_COMPARE(pages.state(), PdfPages::Ready);
        QList<PictureWord> words;
        connect(&pages, &PdfPages::read, this, [&](int page, const QList<PictureWord> &told) {
            QCOMPARE(page, 0);
            words = told;
        });
        pages.readWords(0);
        QTRY_VERIFY(!words.isEmpty());
        QStringList lines{QString()};
        for (qsizetype n = 0; n < words.size(); ++n) {
            if (n > 0 && words[n].line != words[n - 1].line)
                lines.append(QString());
            lines.last() += (lines.last().isEmpty() ? u""_s : u" "_s) + words[n].text;
        }
        QCOMPARE(lines, QStringList({u"Hello wide world"_s, u"second line"_s}));
        QVERIFY(words[0].place.top() < 1.0 / 3 && words[0].place.bottom() > 1.0 / 3 && qAbs(words[0].place.left() - 0.1) < 0.01);
    }

    void whatIsNoDocumentIsRefused()
    {
        PdfPages pages;
        for (const QByteArray &bytes : {QByteArray(), QByteArray("hello"), QByteArray(100'000, '\0'), QByteArray("%PDF-1.7\n1 0 obj")}) {
            pages.open(bytes);
            QTRY_COMPARE(pages.state(), PdfPages::Unreadable);
            QCOMPARE(pages.count(), 0);
        }
        pages.open(document({Qt::red}));
        QTRY_COMPARE(pages.state(), PdfPages::Ready);
    }
};

QTEST_MAIN(PdfTest)
#include "tst_pdf.moc"
