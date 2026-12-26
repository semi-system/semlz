#include "AccountController.h"
#include "ConversationModel.h"
#include "LoginController.h"
#include "MessageModel.h"
#include "RegisterTypes.h"

#include <QDir>
#include <QInputMethodEvent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickView>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

// What a person sees and does, against a fake server in this process. With SCREENSHOTS set to a
// folder, every test leaves pictures there.
class ScreensTest : public QObject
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
        QQuickView view;
        QStringList warnings;

        World()
        {
            QObject::connect(&accounts, &AccountController::currentChanged, &accounts, [this] {
                conversations.setAccount(accounts.current());
                messages.setAccount(accounts.current());
            });
            QObject::connect(view.engine(), &QQmlEngine::warnings, &accounts, [this](const QList<QQmlError> &errors) {
                for (const QQmlError &error : errors)
                    warnings.append(error.toString());
            });
            view.setInitialProperties({{u"accounts"_s, QVariant::fromValue(&accounts)},
                                       {u"login"_s, QVariant::fromValue(&login)},
                                       {u"conversations"_s, QVariant::fromValue(&conversations)},
                                       {u"messages"_s, QVariant::fromValue(&messages)}});
            view.setResizeMode(QQuickView::SizeRootObjectToView);
            view.resize(1100, 740);
            view.loadFromModule("App", "Root");
            view.engine()->singletonInstance<QObject *>("App", "Theme")->setProperty("choice", u"dark"_s);
            view.show();
            view.requestActivate();
        }
        ~World() { view.setSource({}); }

        // The visible item with that name, wherever it is.
        QQuickItem *find(const QString &name) const
        {
            QList<QQuickItem *> items{view.contentItem()};
            while (!items.isEmpty()) {
                QQuickItem *item = items.takeLast();
                if (!item->isVisible())
                    continue;
                if (item->objectName() == name)
                    return item;
                items.append(item->childItems());
            }
            return nullptr;
        }
        bool click(const QString &name)
        {
            if (!QTest::qWaitFor([&] { return find(name) && find(name)->isEnabled(); }))
                return false;
            QTest::qWait(20); // Positions are final after the next layout.
            const QQuickItem *item = find(name);
            QTest::mouseClick(&view, Qt::LeftButton, {}, item->mapToScene({item->width() / 2, item->height() / 2}).toPoint());
            return true;
        }
        QString text(const QString &name) const
        {
            const QQuickItem *item = find(name);
            return item ? item->property("text").toString() : u"(none)"_s;
        }
        void type(const QString &text)
        {
            for (const QChar key : text)
                QTest::keyClick(&view, key.toLatin1());
        }
        // For letters that are not on the keyboard.
        void insert(const QString &text)
        {
            QInputMethodEvent event;
            event.setCommitString(text);
            QCoreApplication::sendEvent(view.focusObject(), &event);
        }
        void press(Qt::Key key, Qt::KeyboardModifiers modifiers = {}) { QTest::keyClick(&view, key, modifiers); }

        // Signs in, receives a message from each of two people and opens the newer one.
        bool open()
        {
            core->tellFakeServer(u"scan"_s);
            if (!QTest::qWaitFor([&] { return accounts.status() == AccountController::Online; }, 10'000))
                return false;
            core->tellFakeServer(u"write"_s, u"1000003:Mai gặp nhé"_s);
            core->tellFakeServer(u"write"_s, u"Chiều nay bạn qua văn phòng được không?"_s);
            if (!QTest::qWaitFor([&] { return conversations.rowCount() == 2; }))
                return false;
            messages.setConversationKey(u"d:1000002"_s);
            return QTest::qWaitFor([&] { return messages.rowCount() == 1 && view.focusObject() == find(u"input"_s); });
        }
        int newestState() const { return messages.index(0).data(MessageModel::StateRole).toInt(); }
        QString newestBody() const { return messages.index(0).data(MessageModel::BodyRole).toString(); }

        void picture(const QString &name)
        {
            const QString target = qEnvironmentVariable("SCREENSHOTS");
            if (target.isEmpty())
                return;
            auto *theme = view.engine()->singletonInstance<QObject *>("App", "Theme");
            for (const QString &choice : {u"light"_s, u"dark"_s}) {
                theme->setProperty("choice", choice);
                QTest::qWait(60);
                view.grabWindow().save(QDir(target).filePath(name + u'-' + choice + u".png"_s));
            }
        }
    };

private slots:
    void initTestCase()
    {
        qml_register_types_App();
        QGuiApplication::setApplicationDisplayName(u"Semlz"_s);
    }

    void theCodeLeadsToTheMessages()
    {
        World world;
        QTRY_VERIFY(world.find(u"code"_s));
        world.picture(u"login-code"_s);

        world.core->tellFakeServer(u"scan"_s);
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s), 10'000);
        QVERIFY(!world.find(u"code"_s));
        world.picture(u"empty"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void shapesStandInForWhatIsStillOnItsWay()
    {
        World world;
        world.core->tellFakeServer(u"delay"_s, u"900"_s);
        world.core->tellFakeServer(u"scan"_s);
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversationSkeleton"_s), 10'000);
        QVERIFY(!world.accounts.complete());
        world.picture(u"skeleton"_s);
        QTRY_VERIFY(world.accounts.complete());
        QTRY_VERIFY(!world.find(u"conversationSkeleton"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aDeclinedCodeOffersANewOne()
    {
        World world;
        world.core->tellFakeServer(u"decline"_s, u"yes"_s);
        QTRY_VERIFY(world.find(u"newCode"_s));
        QVERIFY(!world.find(u"code"_s));
        world.picture(u"login-ended"_s);

        world.core->tellFakeServer(u"decline"_s, u"no"_s);
        QVERIFY(world.click(u"newCode"_s));
        QTRY_VERIFY(world.find(u"code"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aPasswordCanBeUsedInstead()
    {
        World world;
        QVERIFY(world.click(u"mode-password"_s));
        QTRY_VERIFY(world.find(u"phone"_s) && world.find(u"phone"_s)->hasActiveFocus());
        QVERIFY(!world.find(u"submit"_s)->isEnabled());
        world.type(u"0900000001"_s);
        world.press(Qt::Key_Return);
        world.type(u"sai"_s);
        world.press(Qt::Key_Return);
        QTRY_VERIFY(world.text(u"passwordProblem"_s).contains(u"9001"_s));
        world.picture(u"login-refused"_s);

        QVERIFY(world.click(u"password"_s));
        world.press(Qt::Key_A, Qt::ControlModifier);
        world.insert(u"đúng rồi"_s);
        QVERIFY(world.click(u"submit"_s));
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s), 10'000);
        QCOMPARE(world.warnings, QStringList());
    }

    void enterSendsAndShiftEnterAddsALine()
    {
        World world;
        QVERIFY(world.open());
        world.type(u"mot"_s);
        world.press(Qt::Key_Return, Qt::ShiftModifier);
        world.type(u"hai"_s);
        QCOMPARE(world.text(u"input"_s), u"mot\nhai"_s);
        QCOMPARE(world.messages.rowCount(), 1);

        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.newestBody(), u"mot\nhai"_s);
        QCOMPARE(world.text(u"input"_s), QString());
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));

        world.type(u"ba"_s);
        QVERIFY(world.click(u"send"_s));
        QTRY_COMPARE(world.newestBody(), u"ba"_s);
        world.press(Qt::Key_Return); // Nothing to send.
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QCOMPARE(world.messages.rowCount(), 3);
        world.picture(u"chat"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void enterWhileComposingDoesNotSend()
    {
        World world;
        QVERIFY(world.open());
        QInputMethodEvent composing(u"tiếng"_s, {});
        QCoreApplication::sendEvent(world.view.focusObject(), &composing);
        QVERIFY(world.find(u"input"_s)->property("inputMethodComposing").toBool());

        world.press(Qt::Key_Return);
        QTest::qWait(50);
        QCOMPARE(world.messages.rowCount(), 1);
        QVERIFY(!world.text(u"input"_s).contains(u'\n'));
        QCOMPARE(world.warnings, QStringList());
    }

    void unfinishedTextStaysWithItsConversation()
    {
        World world;
        QVERIFY(world.open());
        world.type(u"cho Anh"_s);
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_COMPARE(world.text(u"input"_s), QString());
        world.type(u"cho Phuong"_s);

        world.messages.setConversationKey(u"d:1000002"_s);
        QTRY_COMPARE(world.text(u"input"_s), u"cho Anh"_s);
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_COMPARE(world.text(u"input"_s), u"cho Phuong"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aFailedMessageOffersToSendAgain()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"refuse"_s, u"1"_s);
        world.type(u"x"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Failed));
        QTRY_COMPARE(world.text(u"repair"_s), u"Gửi lại"_s);
        world.picture(u"chat-failed"_s);

        world.core->tellFakeServer(u"refuse"_s, u"no"_s);
        QVERIFY(world.click(u"repair"_s));
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QCOMPARE(world.messages.rowCount(), 2);
        QCOMPARE(world.warnings, QStringList());
    }

    void aRecalledMessageCanBeSeenAgain()
    {
        World world;
        QVERIFY(world.open());
        const QString said = world.newestBody();
        world.core->tellFakeServer(u"recall"_s);
        QTRY_COMPARE(world.newestBody(), u"Tin nhắn đã được thu hồi"_s);
        QCOMPARE(world.messages.rowCount(), 1);
        QCOMPARE(world.conversations.index(0).data(ConversationModel::PreviewRole), u"Tin nhắn đã được thu hồi"_s);
        QTRY_COMPARE(world.text(u"reveal"_s), u"Xem lại"_s);
        world.picture(u"recalled"_s);

        QVERIFY(world.click(u"reveal"_s));
        QTRY_COMPARE(world.newestBody(), said);
        QTRY_COMPARE(world.text(u"reveal"_s), u"Ẩn"_s);
        world.picture(u"recalled-shown"_s);

        QVERIFY(world.click(u"reveal"_s));
        QTRY_COMPARE(world.newestBody(), u"Tin nhắn đã được thu hồi"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void anUnclearMessageAsksBeforeSendingAgain()
    {
        World world;
        QVERIFY(world.open());
        // Neither the answer nor the server's copy arrives.
        world.core->tellFakeServer(u"swallow"_s, u"yes"_s);
        world.type(u"x"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Uncertain));

        world.core->tellFakeServer(u"swallow"_s, u"no"_s);
        QVERIFY(world.click(u"repair"_s));
        QTRY_VERIFY(world.find(u"sendAnyway"_s));
        QTest::qWait(50);
        QCOMPARE(world.newestState(), int(MessageRow::Uncertain));
        world.picture(u"chat-unclear"_s);

        QVERIFY(world.click(u"sendAnyway"_s));
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QCOMPARE(world.warnings, QStringList());
    }

    void anEndedSessionCannotSendAndInvitesToSignIn()
    {
        World world;
        QVERIFY(world.open());
        world.type(u"x"_s);
        world.core->tellFakeServer(u"expire"_s);
        QTRY_VERIFY(world.find(u"loginAgain"_s));
        QVERIFY(world.text(u"input"_s) == u"x"_s);
        QVERIFY(!world.find(u"send"_s)->isEnabled());
        QCOMPARE(world.messages.rowCount(), 1);
        world.picture(u"chat-expired"_s);

        QVERIFY(world.click(u"loginAgain"_s));
        QTRY_VERIFY(world.find(u"code"_s));
        QVERIFY(world.click(u"back"_s));
        QTRY_VERIFY(world.find(u"conversations"_s));

        world.core->tellFakeServer(u"renew"_s);
        world.core->tellFakeServer(u"scan"_s);
        QVERIFY(world.click(u"loginAgain"_s));
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s), 10'000);
        QTRY_VERIFY(!world.find(u"loginAgain"_s));
        QCOMPARE(world.conversations.rowCount(), 2);
        QCOMPARE(world.warnings, QStringList());
    }

    void signingOutLeavesTheMessagesAndDeletingRemovesThem()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"me"_s));
        QTRY_VERIFY(world.find(u"signOut"_s));
        world.picture(u"account-menu"_s);
        QVERIFY(world.click(u"signOut"_s));
        QTRY_VERIFY(world.find(u"confirmSignOut"_s));
        world.picture(u"sign-out"_s);
        QVERIFY(world.click(u"confirmSignOut"_s));
        QTRY_VERIFY(world.find(u"code"_s));
        QTRY_COMPARE(world.accounts.status(), AccountController::Expired);

        QVERIFY(world.click(u"back"_s));
        QTRY_VERIFY(world.find(u"conversations"_s));
        QCOMPARE(world.conversations.rowCount(), 2);
        QVERIFY(world.click(u"me"_s));
        QTRY_VERIFY(world.find(u"signOut"_s));
        QVERIFY(world.click(u"signOut"_s));
        QVERIFY(world.click(u"confirmSignOut"_s));
        QTRY_COMPARE(world.accounts.current(), QString());
        QTRY_VERIFY(world.find(u"code"_s));
        QVERIFY(!world.find(u"back"_s));
        QCOMPARE(world.warnings, QStringList());
    }
};

QTEST_MAIN(ScreensTest)
#include "tst_screens.moc"
