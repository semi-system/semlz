#include "CoreClient.h"

#include <QSignalSpy>
#include <QTest>
#include <QThread>

using namespace Qt::StringLiterals;

class BridgeTest : public QObject
{
    Q_OBJECT

private slots:
    void returnsDemoConversations()
    {
        const auto core = CoreClient::demo(1000, 10);
        QVERIFY(core);
        QCOMPARE(core->accounts().size(), 1);
        QCOMPARE(core->accounts().first().id.size(), 32);

        const auto rows = core->conversations(core->accounts().first().id);

        QCOMPARE(rows.size(), 1000);
        QCOMPARE(rows[0].key, u"d:0"_s);
        QCOMPARE(rows[3].key, u"g:3"_s);
        QVERIFY(rows[0].timestamp > rows[1].timestamp);
    }

    void unicodeSurvives()
    {
        const auto core = CoreClient::demo(14, 10);
        const auto rows = core->conversations(core->accounts().first().id);

        QCOMPARE(rows[1].title, u"Nguyễn Đức 👨‍👩‍👧"_s);
        QCOMPARE(rows[13].title, QString());
    }

    void openEmitsMessagesChanged()
    {
        const auto core = CoreClient::demo(3, 500);
        const QString account = core->accounts().first().id;
        QSignalSpy changed(core.get(), &CoreClient::messagesChanged);
        QSignalSpy done(core.get(), &CoreClient::commandDone);
        QCOMPARE(core->messageWindow(account, u"g:3"_s).size(), 0);

        const quint64 request = core->openConversation(account, u"d:1"_s);

        QTRY_COMPARE_WITH_TIMEOUT(done.size(), 1, 1000);
        QCOMPARE(done[0][0].toULongLong(), request);
        QCOMPARE(done[0][1].toInt(), 0);
        QCOMPARE(changed.size(), 1);
        QCOMPARE(changed[0], (QVariantList{account, u"d:1"_s}));

        const auto rows = core->messageWindow(account, u"d:1"_s);
        QCOMPARE(rows.size(), 50);
        QCOMPARE(rows.last().localId, 499);
        QCOMPARE(rows.last().body, core->conversations(account)[1].preview);
        QCOMPARE(rows.last().state, MessageRow::Sent);
        QCOMPARE(rows.last().kind, MessageKind::Text);
    }

    void loadsOlderAndNewer()
    {
        const auto core = CoreClient::demo(1, 500);
        const QString account = core->accounts().first().id;
        core->openConversation(account, u"d:0"_s);

        for (int i = 0; i < 5; ++i)
            core->loadOlder(account, u"d:0"_s);
        QCOMPARE(core->messageWindow(account, u"d:0"_s).first().localId, 200);
        for (int i = 0; i < 5; ++i)
            core->loadNewer(account, u"d:0"_s);
        QCOMPARE(core->messageWindow(account, u"d:0"_s).last().localId, 499);
    }

    void badArgumentsAreAnsweredNotCrashed_data()
    {
        QTest::addColumn<QString>("account");
        QTest::addColumn<QString>("conversation");
        const QString good = CoreClient::demo(1, 1)->accounts().first().id;
        QTest::newRow("empty account") << QString() << u"d:0"_s;
        QTest::newRow("malformed account") << u"đ:/"_s << u"d:0"_s;
        QTest::newRow("empty key") << good << QString();
        QTest::newRow("unknown prefix") << good << u"x:0"_s;
        QTest::newRow("wrong kind") << good << u"g:0"_s;
        QTest::newRow("lone surrogate") << good << QString(QChar(0xD800));
    }

    void badArgumentsAreAnsweredNotCrashed()
    {
        QFETCH(QString, account);
        QFETCH(QString, conversation);
        const auto core = CoreClient::demo(1, 1);
        QSignalSpy done(core.get(), &CoreClient::commandDone);

        core->openConversation(account, conversation);

        QTRY_COMPARE_WITH_TIMEOUT(done.size(), 1, 1000);
        QCOMPARE(done[0][1].toInt(), 7); // ErrorCode::NotFound
        QCOMPARE(core->messageWindow(account, conversation).size(), 0);
    }

    void signalsArriveOnGuiThread()
    {
        const auto core = CoreClient::demo(3, 10);
        QThread *deliveredOn = nullptr;
        connect(core.get(), &CoreClient::commandDone, core.get(),
                [&] { deliveredOn = QThread::currentThread(); }, Qt::DirectConnection);

        core->runTestHook(CoreClient::TestHook::KeepMarking);

        QTRY_VERIFY_WITH_TIMEOUT(deliveredOn, 1000);
        QCOMPARE(deliveredOn, QThread::currentThread());
    }

    void panicBecomesErrorCode()
    {
        const auto core = CoreClient::demo(3, 10);
        const QString account = core->accounts().first().id;
        QSignalSpy done(core.get(), &CoreClient::commandDone);

        core->runTestHook(CoreClient::TestHook::Panic);
        core->openConversation(account, u"d:1"_s);

        QTRY_COMPARE_WITH_TIMEOUT(done.size(), 2, 1000);
        QCOMPARE(done[0][1].toInt(), 1); // ErrorCode::Internal
        QCOMPARE(done[1][1].toInt(), 0);
    }

    void engineMayOutliveTheClient()
    {
        for (int i = 0; i < 20; ++i) {
            const auto core = CoreClient::demo(3, 10);
            core->runTestHook(CoreClient::TestHook::OutliveClient);
            QTest::qSleep(1);
        }
        QTest::qWait(60); // The last engine keeps waking its deleted client until then.
    }

    void destroyWhileWaking()
    {
        for (int i = 0; i < 100; ++i) {
            const auto core = CoreClient::demo(3, 10);
            core->runTestHook(CoreClient::TestHook::KeepMarking);
            if (i % 2)
                QCoreApplication::processEvents();
        }
        QCoreApplication::processEvents();
    }
};

QTEST_GUILESS_MAIN(BridgeTest)
#include "tst_bridge.moc"
