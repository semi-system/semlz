#include "AccountController.h"
#include "ConversationModel.h"
#include "Language.h"
#include "LoginController.h"
#include "MessageModel.h"
#include "Names.h"
#include "Notifier.h"

#include <QImage>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

// The whole way from a click to a server and back. The server is a fake one in this process.
class LiveTest : public QObject
{
    Q_OBJECT

    struct World
    {
        QTemporaryDir folder;
        std::unique_ptr<CoreClient> core = CoreClient::fake(folder.path());
        AccountController accounts{core.get()};
        LoginController login{core.get()};
        ConversationModel conversations{core.get()};
        MessageModel messages{core.get()};

        World()
        {
            QObject::connect(&accounts, &AccountController::currentChanged, &accounts, [this] {
                conversations.setAccount(accounts.current());
                messages.setAccount(accounts.current());
            });
        }
        // Signs in and opens the conversation with the one friend who writes.
        bool open()
        {
            core->tellFakeServer(u"scan"_s);
            login.startCode();
            if (!QTest::qWaitFor([&] { return accounts.status() == AccountController::Online; }, 10'000))
                return false;
            core->tellFakeServer(u"write"_s, u"chào bạn"_s);
            if (!QTest::qWaitFor([&] { return conversations.rowCount() > 0; }))
                return false;
            messages.setConversationKey(u"d:1000002"_s);
            return QTest::qWaitFor([&] { return messages.rowCount() == 1; });
        }
        QVariant newest(int role) const { return messages.index(0).data(role); }
    };

private slots:
    void aCodeIsShownThenScannedThenGone()
    {
        World world;
        QSignalSpy finished(&world.login, &LoginController::finished);
        QCOMPARE(world.accounts.current(), QString());

        world.login.startCode();
        QCOMPARE(world.login.state(), LoginController::Requesting);
        QTRY_COMPARE(world.login.state(), LoginController::WaitingScan);
        QVERIFY(world.login.codeImage().startsWith(u"data:image/png;base64,"_s));
        QVERIFY(world.login.secondsLeft() > 170 && world.login.secondsLeft() <= 180);

        world.core->tellFakeServer(u"scan"_s);
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 1, 10'000);
        QCOMPARE(world.login.state(), LoginController::Idle);
        QCOMPARE(world.login.codeImage(), QString());
        QTRY_COMPARE(world.accounts.name(), u"Minh Hà"_s);
        QCOMPARE(world.accounts.current().size(), 32);
    }

    void onlyWhatNobodySeesIsNews()
    {
        World world;
        QVERIFY(world.open());
        Notifier notifier(world.core.get());
        QSignalSpy arrived(&notifier, &Notifier::arrived);
        notifier.setInSight(world.accounts.current(), u"d:1000002"_s);
        world.core->tellFakeServer(u"write"_s, u"đang nhìn"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTest::qWait(600);
        QCOMPARE(arrived.size(), 0);

        world.core->tellFakeServer(u"write"_s, u"1000003:một"_s);
        world.core->tellFakeServer(u"write"_s, u"1000003:hai"_s);
        world.core->tellFakeServer(u"write in group"_s, u"ba"_s);
        QTRY_COMPARE(arrived.size(), 1);
        QCOMPARE(arrived[0][1], u"g:9000001"_s);
        QCOMPARE(arrived[0][3], u"Đỗ Ngọc Ánh: ba"_s);
        QCOMPARE(arrived[0][4].toInt(), 1);
        QVERIFY(notifier.unread() >= 3);

        notifier.setInSight({}, {});
        world.core->tellFakeServer(u"write"_s, u"không ai nhìn"_s);
        QTRY_COMPARE(arrived.size(), 2);
        QCOMPARE(arrived[1][3], u"không ai nhìn"_s);
    }

    void silencedConversationsAreNoNews()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"write"_s, u"1000003:một"_s);
        world.core->tellFakeServer(u"write"_s, u"hai"_s);
        QTRY_COMPARE(world.conversations.rowCount(), 2);
        QTRY_COMPARE(world.conversations.index(1).data(ConversationModel::KeyRole), u"d:1000003"_s);
        Notifier notifier(world.core.get());
        const int before = notifier.unread();
        QSignalSpy arrived(&notifier, &Notifier::arrived);
        world.conversations.mute(u"d:1000003"_s, ConversationModel::Always);
        const auto muted = [&](int row) { return world.conversations.index(row).data(ConversationModel::MutedRole).toBool(); };
        QTRY_VERIFY(muted(1));
        QVERIFY(!muted(0));
        QCOMPARE(notifier.unread(), before - 1);
        world.core->tellFakeServer(u"write"_s, u"1000003:im lặng"_s);
        QTRY_VERIFY(muted(0)); // It has moved to the top.
        QTest::qWait(600);
        QCOMPARE(arrived.size(), 0);
        QCOMPARE(notifier.unread(), before - 1);
    }

    void newsShowWhoTheyAreFrom()
    {
        World world;
        const QString path = world.folder.filePath(u"face.png"_s);
        QImage face(300, 300, QImage::Format_RGB32);
        face.fill(Qt::green);
        QVERIFY(face.save(path));
        world.core->tellFakeServer(u"avatar"_s, path); // Of all friends. The group has none.
        QVERIFY(world.open());
        Notifier notifier(world.core.get());
        QSignalSpy arrived(&notifier, &Notifier::arrived);
        const auto middle = [&](int n) {
            const QImage shown = arrived[n][5].value<QImage>();
            return shown.pixelColor(shown.width() / 2, shown.height() / 8);
        };
        // Wait until the friend's picture is known, so that it is not the first letter.
        QTRY_VERIFY(!world.core->conversations(world.accounts.current()).first().avatar.isEmpty());
        world.core->tellFakeServer(u"write"_s, u"một"_s);
        QTRY_COMPARE(arrived.size(), 1);
        QCOMPARE(middle(0), QColor(Qt::green));
        QCOMPARE(arrived[0][5].value<QImage>().pixelColor(0, 0).alpha(), 0); // It is round.

        world.core->tellFakeServer(u"write in group"_s, u"hai"_s);
        QTRY_COMPARE(arrived.size(), 2);
        QCOMPARE(middle(1), Names::face(arrived[1][2].toString(), 256).pixelColor(128, 32));
        QVERIFY(middle(1) != QColor(Qt::green));
    }

    void newsFromAHiddenConversationSayNothingAboutIt()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"write"_s, u"1000003:một"_s);
        const auto isListed = [&] {
            const auto rows = world.conversations.match(world.conversations.index(0), ConversationModel::KeyRole, u"d:1000003"_s);
            return !rows.isEmpty();
        };
        QTRY_VERIFY(isListed());
        const QString account = world.accounts.current();
        QSignalSpy done(world.core.get(), &CoreClient::commandDone);
        world.core->setHiddenPin(account, {}, u"1234"_s);
        QTRY_COMPARE(done.size(), 1);
        Notifier notifier(world.core.get());
        const int before = notifier.unread();
        QSignalSpy arrived(&notifier, &Notifier::arrived);
        world.conversations.setHidden(u"d:1000003"_s, true);
        QTRY_VERIFY(!isListed());
        QCOMPARE(notifier.unread(), before - 1);
        world.core->tellFakeServer(u"write"_s, u"1000003:bí mật"_s);
        QTRY_COMPARE(arrived.size(), 1);
        QCOMPARE(arrived[0][1].toString(), u"d:1000003"_s);
        QCOMPARE(arrived[0][2].toString(), QString());
        QCOMPARE(arrived[0][3].toString(), words(u"news.hidden"_s));
        QVERIFY(arrived[0][5].value<QImage>().isNull());
        QCOMPARE(notifier.unread(), before - 1);
    }

    void aWrongPasswordIsRefusedAndTheRightOneWorks()
    {
        World world;
        world.login.startPassword(u"0900 000 001"_s, u"sai"_s);
        QTRY_COMPARE(world.login.state(), LoginController::Refused);
        QCOMPARE(world.login.serverCode(), 18017);
        QCOMPARE(world.accounts.current(), QString());

        world.login.startPassword(u"+84900000001"_s, u"đúng rồi"_s);
        QTRY_COMPARE(world.accounts.status(), AccountController::Online);
    }

    void cancellingALoginForgetsIt()
    {
        World world;
        world.login.startCode();
        QTRY_COMPARE(world.login.state(), LoginController::WaitingScan);
        world.login.cancel();
        QCOMPARE(world.login.state(), LoginController::Idle);
        world.core->tellFakeServer(u"scan"_s);
        QTest::qWait(300);
        QCOMPARE(world.accounts.current(), QString());
    }

    void aSentMessageIsShownAndConfirmed()
    {
        World world;
        QVERIFY(world.open());
        QCOMPARE(world.newest(MessageModel::BodyRole), u"chào bạn"_s);

        world.messages.send(u"  Chào Ánh\n"_s);

        QTRY_COMPARE(world.messages.rowCount(), 2);
        QCOMPARE(world.newest(MessageModel::BodyRole), u"Chào Ánh"_s);
        QVERIFY(world.newest(MessageModel::OutgoingRole).toBool());
        QTRY_COMPARE(world.newest(MessageModel::StateRole).toInt(), int(MessageRow::Sent));
        QCOMPARE(world.messages.rowCount(), 2);
    }

    void nothingButSpaceIsNotSent()
    {
        World world;
        QVERIFY(world.open());
        QSignalSpy done(world.core.get(), &CoreClient::commandDone);
        world.messages.send(u" \n\t "_s);
        QTest::qWait(50);
        QCOMPARE(world.messages.rowCount(), 1);
        QCOMPARE(done.size(), 0);
    }

    void aRefusedMessageCanBeSentAgain()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"refuse"_s, u"1"_s);
        world.messages.send(u"một"_s);
        QTRY_COMPARE(world.newest(MessageModel::StateRole).toInt(), int(MessageRow::Failed));

        world.core->tellFakeServer(u"refuse"_s, u"no"_s);
        world.messages.retry(world.newest(MessageModel::LocalIdRole).toLongLong());
        QTRY_COMPARE(world.newest(MessageModel::StateRole).toInt(), int(MessageRow::Sent));
        QCOMPARE(world.messages.rowCount(), 2);
    }

    void textThatCannotBeSentComesBack()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"expire"_s);
        QTRY_COMPARE(world.accounts.status(), AccountController::Expired);
        QSignalSpy returned(&world.messages, &MessageModel::sendFailed);
        world.messages.send(u"giữ lại"_s);
        QTRY_COMPARE(returned.size(), 1);
        QCOMPARE(returned[0][0], world.messages.draftName());
        QCOMPARE(returned[0][1], u"giữ lại"_s);
        QCOMPARE(world.messages.draft(world.messages.draftName()), u"giữ lại"_s);
    }

    void aConversationIsReadOnlyWhileSomeoneIsLooking()
    {
        World world;
        QVERIFY(world.open());
        const auto unread = [&] { return world.accounts.unread(); };
        QTRY_COMPARE(unread(), 1);

        world.messages.setReading(true);
        QTRY_COMPARE(unread(), 0);
        world.core->tellFakeServer(u"write"_s, u"hai"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTRY_COMPARE(unread(), 0);

        world.messages.setReading(false);
        world.core->tellFakeServer(u"write"_s, u"ba"_s);
        QTRY_COMPARE(unread(), 1);
        QTest::qWait(50);
        QCOMPARE(unread(), 1);
    }

    void anEndedSessionIsRenewedWithItsHistory()
    {
        World world;
        QVERIFY(world.open());
        const QString account = world.accounts.current();
        world.core->tellFakeServer(u"expire"_s);
        QTRY_COMPARE(world.accounts.status(), AccountController::Expired);
        QCOMPARE(world.messages.rowCount(), 1);

        world.core->tellFakeServer(u"renew"_s);
        world.core->tellFakeServer(u"scan"_s);
        world.login.startCode(account);
        QTRY_COMPARE_WITH_TIMEOUT(world.accounts.status(), AccountController::Online, 10'000);
        QCOMPARE(world.accounts.current(), account);
        QCOMPARE(world.conversations.rowCount(), 1);
    }

    void theAccountShownLastIsShownAgain()
    {
        World world;
        QVERIFY(world.open());
        const QString first = world.accounts.current();
        world.core->tellFakeServer(u"scan as other"_s);
        QSignalSpy finished(&world.login, &LoginController::finished);
        world.login.startCode();
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 1, 10'000);
        const QString second = finished[0][0].toString();
        QVERIFY(!second.isEmpty() && second != first);
        QCOMPARE(world.accounts.current(), first); // Nobody has asked for the other one yet.
        QCOMPARE(world.accounts.all().size(), 2);

        const QString file = world.folder.filePath(u"interface.ini"_s);
        {
            AccountController remembering(world.core.get(), file);
            QCOMPARE(remembering.current(), first);
            remembering.setCurrent(second);
        }
        QCOMPARE(AccountController(world.core.get(), file).current(), second);
    }

    void signingOutKeepsTheHistoryUnlessAskedOtherwise()
    {
        World world;
        QVERIFY(world.open());
        world.accounts.signOut();
        QTRY_COMPARE(world.accounts.status(), AccountController::Expired);
        QCOMPARE(world.conversations.rowCount(), 1);

        world.accounts.deleteData();
        QTRY_COMPARE(world.accounts.current(), QString());
        QCOMPARE(world.conversations.rowCount(), 0);
        QCOMPARE(world.messages.conversationKey(), QString());
    }
};

QTEST_MAIN(LiveTest)
#include "tst_live.moc"
