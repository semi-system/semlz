#include "CrashNotes.h"

#include <QProcess>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

class CrashTest : public QObject
{
    Q_OBJECT

private slots:
    void notesTellWhereItWas_data()
    {
        QTest::addColumn<QString>("way");
        QTest::newRow("read") << u"read"_s;
        QTest::newRow("abort") << u"abort"_s;
        QTest::newRow("throw") << u"throw"_s;
    }
    void notesTellWhereItWas()
    {
        QFETCH(QString, way);
        const QTemporaryDir folder;
        const QString fresh = folder.filePath(u"crash.new.txt"_s), kept = folder.filePath(u"crash.txt"_s);
        QProcess crasher;
        crasher.start(QStringLiteral(CRASHER), {fresh, way});
        QVERIFY(crasher.waitForFinished());
        QVERIFY(crasher.exitStatus() == QProcess::CrashExit || crasher.exitCode() != 0);

        QFile steps(folder.filePath(u"steps.txt"_s));
        QVERIFY(steps.open(QFile::WriteOnly) && steps.write("  1.0 s  click on headerFace\n"));
        steps.close();
        QVERIFY(takeCrashNotes(fresh, kept, {}, steps.fileName()));
        QVERIFY(!QFileInfo::exists(fresh));
        QFile file(kept);
        QVERIFY(file.open(QFile::ReadOnly));
        const QString notes = QString::fromUtf8(file.readAll());
        QVERIFY2(notes.startsWith(u"1.2.3, at "), qPrintable(notes));
        QVERIFY2(notes.count(u"crasher"_s) >= 1, qPrintable(notes));
        QVERIFY2(notes.count(u'\n') > 2, qPrintable(notes));
        QVERIFY2(!notes.contains(u"nobody should"_s), qPrintable(notes));
        QVERIFY2(notes.endsWith(u"click on headerFace\n"_s), qPrintable(notes));
        QVERIFY2(!notes.contains(u'/') && !notes.contains(u'\\'), qPrintable(notes));
        // It is told once.
        QVERIFY(!takeCrashNotes(fresh, kept, {}));
    }

    void nothingIsWrittenWithoutACrash()
    {
        const QTemporaryDir folder;
        const QString fresh = folder.filePath(u"crash.new.txt"_s);
        QCOMPARE(QProcess::execute(QStringLiteral(CRASHER), {fresh, u"end"_s}), 0);
        QVERIFY(!takeCrashNotes(fresh, folder.filePath(u"crash.txt"_s), {}));
    }

    void theSystemIsUnderstood()
    {
        const QString event = u"<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Application Error'/>"
            "<EventID Qualifiers='0'>1000</EventID><TimeCreated SystemTime='2026-01-02T03:04:05.0000000Z'/></System><EventData>"
            "<Data>Semlz.exe</Data><Data>26.12.30.0</Data><Data>6b32712a</Data><Data>Qt6Qml.dll</Data><Data>6.10.2.0</Data><Data>69720701</Data>"
            "<Data>c0000409</Data><Data>0000000000040cc4</Data><Data>2354</Data><Data>01dd</Data>"
            "<Data>C:\\Users\\somebody\\Semlz.exe</Data></EventData></Event>"_s;
        QCOMPARE(notesFromEvent(event, u"semlz.exe"_s), u"26.12.30.0, at 1767323045: error c0000409, as the system tells\n  Qt6Qml.dll+0x40cc4\n"_s);
        QCOMPARE(notesFromEvent(event, u"other.exe"_s), QString());
        QCOMPARE(notesFromEvent(u"nonsense"_s, u"semlz.exe"_s), QString());
    }
};

QTEST_GUILESS_MAIN(CrashTest)
#include "tst_crash.moc"
