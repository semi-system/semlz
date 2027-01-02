#include "AccountController.h"
#include "AppLock.h"
#include "CallController.h"
#include "ContactModel.h"
#include "ConversationModel.h"
#include "Credits.h"
#include "LoginController.h"
#include "MessageModel.h"
#include "People.h"
#include "PictureProvider.h"
#include "Preferences.h"
#include "ScreenGrab.h"
#include "RegisterTypes.h"
#include "FramePacing.h"
#include "Steps.h"
#include "Support.h"
#include "FaceSheet.h"
#include "Updater.h"

#include <QBuffer>
#include <QClipboard>
#include <QCryptographicHash>
#include <QPainter>
#include <QPdfWriter>
#include <QDir>
#include <QGuiApplication>
#include <QInputMethodEvent>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMimeData>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQmlApplicationEngine>
#include <QQuickTextDocument>
#include <QQuickView>
#include <QPainter>
#include <QSignalSpy>
#include <QStyleHints>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QTextBlock>
#include <QTextDocument>
#include <QTextLayout>
#include <QUrlQuery>

using namespace Qt::StringLiterals;

// What a person sees and does, against a fake server in this process. With SCREENSHOTS set to a
// folder, every test leaves pictures there.
class ScreensTest : public QObject
{
    Q_OBJECT

    struct World
    {
        QTemporaryDir ownFolder;
        std::unique_ptr<CoreClient> core;
        AppLock appLock;
        AccountController accounts;
        LoginController login;
        ContactModel contacts;
        ConversationModel conversations;
        MessageModel messages;
        CallController call;
        QQuickView view;
        QStringList warnings;

        explicit World(const QString &folder = {})
            : core(CoreClient::fake(folder.isEmpty() ? ownFolder.path() : folder)), appLock(core.get()), accounts(core.get()),
              login(core.get()), contacts(core.get()), conversations(core.get()), messages(core.get()), call(core.get())
        {
            const auto showCurrent = [this] {
                contacts.setAccount(accounts.current());
                conversations.setAccount(accounts.current());
                messages.setAccount(accounts.current());
            };
            QObject::connect(&accounts, &AccountController::currentChanged, &accounts, showCurrent);
            showCurrent();
            QObject::connect(view.engine(), &QQmlEngine::warnings, &accounts, [this](const QList<QQmlError> &errors) {
                for (const QQmlError &error : errors)
                    warnings.append(error.toString());
            });
            view.engine()->addImageProvider(u"media"_s, new PictureProvider(core.get()));
            view.setInitialProperties({{u"appLock"_s, QVariant::fromValue(&appLock)},
                                       {u"accounts"_s, QVariant::fromValue(&accounts)},
                                       {u"login"_s, QVariant::fromValue(&login)},
                                       {u"contacts"_s, QVariant::fromValue(&contacts)},
                                       {u"conversations"_s, QVariant::fromValue(&conversations)},
                                       {u"messages"_s, QVariant::fromValue(&messages)},
                                       {u"call"_s, QVariant::fromValue(&call)}});
            view.setResizeMode(QQuickView::SizeRootObjectToView);
            view.resize(1100, 740);
            view.loadFromModule("App", "Root");
            view.engine()->singletonInstance<QObject *>("App", "Theme")->setProperty("choice", u"dark"_s);
            view.show();
            view.requestActivate();
        }
        ~World()
        {
            view.setSource({});
            QTest::qWait(30); // Pictures that were given up are still answered.
        }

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
            // Until it stands still. A busy computer lays things out late.
            const auto middle = [&] {
                const QQuickItem *item = find(name);
                return item ? item->mapToScene({item->width() / 2, item->height() / 2}).toPoint() : QPoint(-1, -1);
            };
            QPoint place;
            for (int still = 0, tries = 0; still < 2 && tries < 100; ++tries) {
                const QPoint before = place;
                QTest::qWait(12);
                place = middle();
                still = place == before && place.x() >= 0 ? still + 1 : 0;
            }
            if (place.x() < 0)
                return false;
            QTest::mouseClick(&view, Qt::LeftButton, {}, place);
            return true;
        }
        // In its middle.
        void clickOn(const QQuickItem *item, Qt::MouseButton button)
        {
            QTest::mouseClick(&view, button, {}, item->mapToScene({item->width() / 2, item->height() / 2}).toPoint());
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

        // Scrolls the settings to it, and clicks.
        bool clickSetting(const QString &name)
        {
            if (!QTest::qWaitFor([&] { return find(name) != nullptr; }))
                return false;
            QQuickItem *scroll = find(u"settingsScroll"_s), *content = scroll->property("contentItem").value<QQuickItem *>();
            // A busy computer still adds to the page below while this scrolls.
            const bool isSeen = QTest::qWaitFor([&] {
                const QQuickItem *item = find(name);
                if (!item)
                    return false;
                const qreal most = scroll->property("contentHeight").toReal() - scroll->height();
                scroll->setProperty("contentY", std::clamp<qreal>(item->mapToItem(content, {0, 0}).y() - 200, 0, std::max<qreal>(0, most)));
                return item->mapToScene({0, item->height()}).y() <= view.height();
            });
            return isSeen && click(name);
        }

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
        Preferences::instance().setProperty("language", u"vi"_s);
        qml_register_types_App();
        useCompiledInterface();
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

    void someoneWithoutMessagesCanBeWrittenTo()
    {
        World world;
        world.core->tellFakeServer(u"scan"_s);
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"findSomeone"_s), 10'000);
        world.picture(u"no-messages"_s);
        QVERIFY(world.click(u"findSomeone"_s));
        QTRY_VERIFY(world.find(u"contacts"_s));
        QTRY_COMPARE(world.contacts.rowCount(), 4); // Three friends and one's own notes.
        QVERIFY(world.click(u"people groups"_s));
        QTRY_COMPARE(world.contacts.rowCount(), 1);
        QVERIFY(world.click(u"people friends"_s));
        QTRY_COMPARE(world.contacts.rowCount(), 4);
        world.picture(u"people"_s);

        QVERIFY(world.click(u"contactSearch"_s));
        world.type(u"phuong"_s);
        QTRY_COMPARE(world.contacts.rowCount(), 1);
        const QQuickItem *list = world.find(u"contacts"_s);
        QTest::qWait(30);
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, list->mapToScene({100, 28}).toPoint());
        QTRY_COMPARE(world.messages.conversationKey(), u"d:1000003"_s);
        QTRY_VERIFY(world.view.focusObject() == world.find(u"input"_s));
        world.type(u"chao"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.newestBody(), u"chao"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));

        QVERIFY(world.click(u"section-chats"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 1);
        QCOMPARE(world.conversations.index(0).data(ConversationModel::TitleRole), u"Lê Phượng"_s);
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

    void aChangedCodeAsksToBeScannedToo()
    {
        World world;
        QTRY_VERIFY(world.find(u"code"_s));
        world.core->tellFakeServer(u"change code"_s);
        world.core->tellFakeServer(u"scan"_s);
        QTRY_VERIFY(world.text(u"codeHint"_s).startsWith(u"Zalo vừa đổi mã"_s));
        QVERIFY(world.find(u"code"_s));
        world.picture(u"login-changed"_s);

        world.core->tellFakeServer(u"scan"_s);
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s), 10'000);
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
        QTRY_COMPARE(world.text(u"passwordProblem"_s), words(u"login.problem.password"_s));
        world.picture(u"login-refused"_s);

        QVERIFY(world.click(u"password"_s));
        world.press(Qt::Key_A, Qt::ControlModifier);
        world.insert(u"đúng rồi"_s);
        QVERIFY(world.click(u"submit"_s));
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s), 10'000);
        QCOMPARE(world.warnings, QStringList());
    }

    void aPhoneThatNeverConfirmsIsNotWaitedForSilently()
    {
        World world;
        QTRY_VERIFY(world.find(u"code"_s));
        world.find(u"loginPage"_s)->setProperty("patienceMs", 300);
        QImage face(120, 90, QImage::Format_RGB32);
        face.fill(Qt::darkGreen);
        const QString file = world.ownFolder.filePath(u"face.png"_s);
        QVERIFY(face.save(file));
        world.core->tellFakeServer(u"avatar"_s, file);
        world.core->tellFakeServer(u"hesitate"_s, u"yes"_s);
        world.core->tellFakeServer(u"scan"_s);
        QTRY_COMPARE(world.login.state(), LoginController::WaitingConfirm);
        QVERIFY(!world.find(u"stuckHint"_s));
        QTRY_VERIFY(world.find(u"scannedFace"_s));
        QTRY_VERIFY(world.find(u"stuckHint"_s));
        world.picture(u"login-stuck"_s);
        world.core->tellFakeServer(u"hesitate"_s, u"no"_s);
        QVERIFY(world.click(u"codeAfterAll"_s));
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s), 10'000);
        QCOMPARE(world.warnings, QStringList());
    }

    void lettersInAPictureAreAskedFor()
    {
        World world;
        world.core->tellFakeServer(u"letters"_s, u"AB12"_s);
        QVERIFY(world.click(u"mode-password"_s));
        QTRY_VERIFY(world.find(u"phone"_s) && world.find(u"phone"_s)->hasActiveFocus());
        world.type(u"0900000001"_s);
        world.press(Qt::Key_Return);
        world.insert(u"đúng rồi"_s);
        world.press(Qt::Key_Return);
        QTRY_VERIFY(world.find(u"letters"_s) && world.find(u"letters"_s)->hasActiveFocus());
        QVERIFY(!world.find(u"passwordProblem"_s));
        QVERIFY(!world.find(u"submit"_s)->isEnabled());
        QTest::qWait(100);
        world.picture(u"login-letters"_s);
        world.type(u"XY"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.text(u"passwordProblem"_s), words(u"login.letters.wrong"_s));
        QTRY_COMPARE(world.find(u"letters"_s)->property("text").toString(), QString());
        QVERIFY(world.click(u"otherLetters"_s));
        QTRY_VERIFY(!world.find(u"passwordProblem"_s));
        world.type(u"AB12"_s);
        world.press(Qt::Key_Return);
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s), 10'000);
        QCOMPARE(world.warnings, QStringList());
    }

    void aStrangersMovingPictureWaitsForAClick()
    {
        World world;
        world.core->tellFakeServer(u"stranger"_s, u"1000009:0900000009:Bùi Gia Hân"_s);
        QVERIFY(world.open());
        world.core->tellFakeServer(u"write"_s, u"1000009:Chào bạn"_s);
        QTRY_COMPARE(world.conversations.rowCount(), 3);
        world.messages.setConversationKey(u"d:1000009"_s);
        world.core->tellFakeServer(u"send film from"_s, u"1000009:"_s + QStringLiteral(TEST_DATA "/moving.gif"));
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTRY_VERIFY(world.find(u"picture"_s));
        QTest::qWait(400);
        QVERIFY(!world.find(u"moving"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aSearchIsEndedWithAButton()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(!world.find(u"endSearch"_s));
        QVERIFY(world.click(u"search"_s));
        world.type(u"abc"_s);
        QTRY_VERIFY(world.find(u"endSearch"_s) && !world.find(u"conversations"_s));
        world.picture(u"search-end"_s);
        QVERIFY(world.click(u"endSearch"_s));
        QTRY_VERIFY(world.find(u"conversations"_s) && !world.find(u"endSearch"_s));
        QCOMPARE(world.find(u"search"_s)->property("text").toString(), QString());
        QCOMPARE(world.warnings, QStringList());
    }

    void settingsSayWhoseTheyAre()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-settings"_s));
        for (const char *page : {"account", "looks", "privacy", "data"}) {
            QVERIFY(world.click(u"page "_s + QLatin1String(page)));
            QTest::qWait(150);
            world.picture(u"settings-own-"_s + QLatin1String(page));
        }
        QCOMPARE(world.warnings, QStringList());
    }

    void theChosenFolderIsShownAtOnce()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-settings"_s));
        const auto shows = [&](const QString &words) {
            QList<QQuickItem *> items{world.view.contentItem()};
            while (!items.isEmpty()) {
                const QQuickItem *item = items.takeLast();
                if (item->isVisible() && item->property("text").toString() == words)
                    return true;
                items.append(item->childItems());
            }
            return false;
        };
        const auto away = qScopeGuard([] { Preferences::instance().setProperty("downloads", QString()); });
        const QTemporaryDir folder;
        QTRY_VERIFY(shows(Preferences::instance().place(u"downloads"_s)));
        Preferences::instance().setFolder(u"downloads"_s, QUrl::fromLocalFile(folder.path()));
        QTRY_VERIFY(shows(QDir::toNativeSeparators(folder.path())));
    }

    void aForgottenPasswordIsReplaced()
    {
        World world;
        QVERIFY(world.click(u"mode-password"_s));
        QTRY_VERIFY(world.find(u"phone"_s) && world.find(u"phone"_s)->hasActiveFocus());
        QVERIFY(world.click(u"forgot"_s));
        QVERIFY(!world.find(u"password"_s));
        QVERIFY(!world.find(u"submit"_s)->isEnabled());
        world.type(u"0900000009"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.text(u"passwordProblem"_s), words(u"login.problem.noNumber"_s));

        QVERIFY(world.click(u"phone"_s));
        world.press(Qt::Key_A, Qt::ControlModifier);
        world.type(u"0900000001"_s);
        world.press(Qt::Key_Return);
        QTRY_VERIFY(world.find(u"resetCode"_s) && world.find(u"resetCode"_s)->hasActiveFocus());
        QVERIFY(world.text(u"howToGetCode"_s).contains(u"ZALOPC"_s));
        QTest::qWait(100);
        world.picture(u"login-reset-code"_s);
        world.type(u"111111"_s);
        world.press(Qt::Key_Return);
        QTRY_VERIFY(world.find(u"passwordProblem"_s));
        QVERIFY(world.text(u"passwordProblem"_s).contains(u"18019"_s));
        world.press(Qt::Key_A, Qt::ControlModifier);
        world.type(u"246810"_s);
        world.press(Qt::Key_Return);

        QTRY_VERIFY(world.find(u"password"_s) && world.find(u"password"_s)->hasActiveFocus());
        world.insert(u"chỉ có chữ"_s);
        QVERIFY(!world.find(u"submit"_s)->isEnabled());
        world.insert(u" 9!"_s);
        QVERIFY(world.find(u"submit"_s)->isEnabled());
        QTest::qWait(100);
        world.picture(u"login-reset-new"_s);
        world.press(Qt::Key_Return);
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

    void stepsAreNotedWithoutNames()
    {
        QCOMPARE(Steps::plain(u"headerFace"_s), u"headerFace"_s);
        QCOMPARE(Steps::plain(u"section-people"_s), u"section-people"_s);
        for (const QString &name : {u"recipient d:1000003"_s, u"recipient mai"_s})
            QCOMPARE(Steps::plain(name), u"recipient"_s);
        QCOMPARE(Steps::plain(u"pack-11"_s), u"pack"_s);
        QCOMPARE(Steps::plain(u"1000003"_s), QString());

        const QTemporaryDir folder;
        const QString file = folder.filePath(u"steps.txt"_s);
        Steps steps(file);
        World world;
        QVERIFY(world.open());
        world.type(u"bi mat"_s);
        QVERIFY(world.click(u"headerFace"_s));
        QTRY_VERIFY(world.find(u"personShare"_s));
        QTest::qWait(300);
        QVERIFY(world.click(u"personShare"_s));
        QVERIFY(world.click(u"recipient d:1000003"_s));
        world.press(Qt::Key_Escape);
        QFile written(file);
        QVERIFY(written.open(QFile::ReadOnly));
        const QString all = QString::fromUtf8(written.readAll());
        for (const char *part : {"click on headerFace", "click on personShare", "click on recipient\n", "Escape"})
            QVERIFY2(all.contains(QLatin1String(part)), qPrintable(all));
        QVERIFY2(!all.contains(u"100000"_s) && !all.contains(u"mat"_s), qPrintable(all));
        for (int n = 0; n < 100; ++n)
            steps.add(u"again"_s);
        QVERIFY(QFileInfo(file).size() < 1000);
    }

    void aCrashIsToldOnce()
    {
        QTemporaryDir folder;
        QFile notes(folder.filePath(u"crash.txt"_s)), log(folder.filePath(u"log.txt"_s));
        QVERIFY(notes.open(QFile::WriteOnly) && notes.write("1.2.3, at 1: error\n") && log.open(QFile::WriteOnly) && log.write("1.0 im_engine started\n"));
        notes.close();
        log.close();
        Support::setLog(log.fileName());
        Support::setCrash(notes.fileName(), true);
        const auto away = qScopeGuard([] {
            Support::setLog({});
            Support::setCrash({}, false);
        });
        {
            World world;
            QTRY_VERIFY(world.find(u"toastAction"_s));
            world.picture(u"crash-told"_s);
            auto *support = world.view.engine()->singletonInstance<Support *>("App", "Support");
            QVERIFY(support);
            const QString copy = folder.filePath(u"copy.txt"_s);
            support->saveLog(QUrl::fromLocalFile(copy));
            QFile saved(copy);
            QVERIFY(saved.open(QFile::ReadOnly));
            const QByteArray all = saved.readAll();
            QVERIFY2(all.contains("im_engine started") && all.contains("1.2.3, at 1: error"), all.constData());
        }
        World again;
        QTest::qWait(100);
        QVERIFY(!again.find(u"toastAction"_s));
    }

    void aPictureIsHadFromItsOtherAddress()
    {
        World world;
        QVERIFY(world.open());
        QImage image(200, 100, QImage::Format_RGB32);
        image.fill(Qt::darkCyan);
        const QString file = world.ownFolder.filePath(u"large.png"_s);
        QVERIFY(image.save(file));
        world.core->tellFakeServer(u"offer file"_s, u"large.png:"_s + file);
        world.core->tellFakeServer(u"send film"_s, QStringLiteral(TEST_DATA "/moving.gif"));
        QTRY_COMPARE(world.messages.rowCount(), 2);
        const QUrl server(world.messages.index(0).data(MessageModel::UrlRole).toString());
        const auto at = [&](const QString &name) { return server.resolved(QUrl(name)).toString(); };
        // The one that is meant for here is gone.
        const QJsonObject params{{u"width"_s, 200}, {u"height"_s, 100}, {u"hd"_s, at(u"large.png"_s)}};
        const QJsonObject content{{u"href"_s, at(u"gone.png"_s)}, {u"params"_s, params}};
        world.core->tellFakeServer(u"send other"_s, u"chat.photo:"_s + QString::fromUtf8(QJsonDocument(content).toJson(QJsonDocument::Compact)));
        QTRY_COMPARE(world.messages.rowCount(), 3);
        QTRY_VERIFY(world.find(u"picture"_s));
        QTRY_COMPARE(world.find(u"picture"_s)->property("status").toInt(), 1); // Image.Ready
        // Only about the one that is gone.
        QCOMPARE(world.warnings.size(), 1);
        QVERIFY(world.warnings[0].contains(u"no picture"_s));
    }

    void theCardOfAGroupIsStillThereAfterAnotherSignIn()
    {
        World world;
        QVERIFY(world.open());
        const QString first = world.accounts.current();
        world.messages.setConversationKey(u"g:9000001"_s);
        world.messages.send(u"Chào nhóm"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        for (int n = 0; n < 6; ++n) {
            QImage image(400, 300, QImage::Format_RGB32);
            image.fill(QColor::fromHsv(n * 50, 180, 200));
            const QString file = world.ownFolder.filePath(u"in-group-%1.png"_s.arg(n));
            QVERIFY(image.save(file));
            world.core->tellFakeServer(u"offer file"_s, u"in-group-%1.png:"_s.arg(n) + file);
            world.core->tellFakeServer(u"show group"_s, u"in-group-%1.png"_s.arg(n));
        }
        QTRY_VERIFY(world.messages.rowCount() >= 2);
        const auto look = [&] {
            if (!world.click(u"headerFace"_s) || !QTest::qWaitFor([&] { return world.find(u"groupCardLeave"_s); }))
                return false;
            QTest::qWait(300);
            const QQuickItem *name = world.find(u"groupCardName"_s);
            const bool seen = name && name->width() > 0 && world.find(u"groupCardMembers"_s);
            world.press(Qt::Key_Escape);
            return seen && QTest::qWaitFor([&] { return !world.find(u"groupCardName"_s); });
        };
        QVERIFY(look());
        for (int round = 0; round < 3; ++round) {
            QVERIFY(world.click(u"me"_s));
            world.core->tellFakeServer(round % 2 ? u"scan"_s : u"scan as other"_s);
            QVERIFY(world.click(u"addAccount"_s));
            QTRY_VERIFY(world.find(u"loginPage"_s) || world.accounts.current() != first);
            QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s) && !world.find(u"loginPage"_s), 10'000);
            QTest::qWait(200);
            world.accounts.setCurrent(first);
            QTRY_COMPARE(world.accounts.current(), first);
            QTRY_VERIFY(world.conversations.rowCount() >= 3);
            world.messages.setConversationKey(u"g:9000001"_s);
            QTRY_VERIFY(world.messages.rowCount() > 0);
            QVERIFY2(look(), qPrintable(QString::number(round)));
            QCOMPARE(world.warnings, QStringList());
        }
    }

    void aSecondPersonIsShownAndBothCanBeReached()
    {
        World world;
        QVERIFY(world.open());
        const QString first = world.accounts.current();
        QVERIFY(world.click(u"me"_s));
        QTRY_VERIFY(world.find(u"addAccount"_s));
        world.core->tellFakeServer(u"scan as other"_s);
        QVERIFY(world.click(u"addAccount"_s));
        QTRY_VERIFY_WITH_TIMEOUT(world.accounts.name() == u"Shop Hoa Cúc"_s, 10'000);
        QTRY_VERIFY(world.find(u"conversations"_s));
        QCOMPARE(world.messages.conversationKey(), QString());
        QTRY_COMPARE(world.accounts.status(), AccountController::Online);
        QCOMPARE(world.conversations.rowCount(), 0);

        world.core->tellFakeServer(u"write to other"_s, u"cho shop"_s);
        QTRY_COMPARE(world.conversations.rowCount(), 1);
        world.picture(u"two-accounts"_s);
        // The other one is not in the bar. What waits there is told where it is chosen.
        QVERIFY(!world.find(u"other"_s));
        QVERIFY(world.click(u"me"_s));
        QTRY_VERIFY(world.find(u"other"_s) && world.find(u"current"_s));
        const QVariantList all = world.accounts.all();
        const int there = all[all[0].toMap()[u"account"_s] == first ? 0 : 1].toMap()[u"unread"_s].toInt();
        QVERIFY(there > 0 && world.find(u"unreadThere"_s));
        QCOMPARE(world.find(u"unreadThere"_s)->property("count").toInt(), there);
        world.picture(u"switch-account"_s);
        QVERIFY(world.click(u"other"_s));
        QTRY_VERIFY(world.find(u"conversations"_s));
        QTRY_COMPARE(world.accounts.current(), first);
        QCOMPARE(world.conversations.rowCount(), 2);
        QCOMPARE(world.warnings, QStringList());
    }

    void unfinishedTextSurvivesSigningInAgain()
    {
        World world;
        QVERIFY(world.open());
        world.type(u"dang go"_s);
        world.core->tellFakeServer(u"expire"_s);
        QVERIFY(world.click(u"loginAgain"_s));
        QTRY_VERIFY(world.find(u"code"_s));
        world.core->tellFakeServer(u"renew"_s);
        world.core->tellFakeServer(u"scan"_s);
        QTRY_VERIFY_WITH_TIMEOUT(world.find(u"conversations"_s), 10'000);
        QTRY_COMPARE(world.text(u"input"_s), u"dang go"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void returnedTextGoesBackToItsOwnConversation()
    {
        World world;
        QVERIFY(world.open());
        const QString anh = world.messages.draftName();
        world.messages.setConversationKey(u"d:1000003"_s);
        world.type(u"cho Phuong"_s);

        world.messages.keepDraft(anh, u"cho Anh"_s);
        emit world.messages.sendFailed(anh, u"cho Anh"_s);
        QCOMPARE(world.text(u"input"_s), u"cho Phuong"_s);
        emit world.messages.sendFailed(world.messages.draftName(), u"truoc"_s);
        QCOMPARE(world.text(u"input"_s), u"truoc\ncho Phuong"_s);

        world.messages.setConversationKey(u"d:1000002"_s);
        QTRY_COMPARE(world.text(u"input"_s), u"cho Anh"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void theSendButtonTakesTheWordBeingComposedAlong()
    {
        World world;
        QVERIFY(world.open());
        world.type(u"xin "_s);
        QInputMethodEvent composing(u"chào"_s, {});
        QCoreApplication::sendEvent(world.view.focusObject(), &composing);
        QVERIFY(world.click(u"send"_s));
        QTRY_COMPARE(world.newestBody(), u"xin chào"_s);
        QCOMPARE(world.text(u"input"_s), QString());
        QCOMPARE(world.warnings, QStringList());
    }

    void nothingOffersToSendWhileSignedOut()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"refuse"_s, u"1"_s);
        world.type(u"x"_s);
        world.press(Qt::Key_Return);
        QTRY_VERIFY(world.find(u"repair"_s));
        world.core->tellFakeServer(u"expire"_s);
        QTRY_VERIFY(world.find(u"loginAgain"_s));
        QVERIFY(!world.find(u"repair"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void anAccountThatCannotBeOpenedCanBeTriedAgain()
    {
        QTemporaryDir folder;
        {
            World world(folder.path());
            QVERIFY(world.open());
        }
        // Without its key the account cannot be opened.
        QDir files(folder.path());
        const QString key = files.entryList({u"account-*"_s}).value(0);
        QVERIFY(files.rename(key, u"away"_s));
        World world(folder.path());
        QTRY_COMPARE(world.accounts.status(), AccountController::Unavailable);
        QVERIFY(world.click(u"tryAgain"_s));
        QTRY_VERIFY(world.text(u"toast"_s).startsWith(u"Vẫn chưa mở"_s));
        world.picture(u"unavailable"_s);

        QVERIFY(files.rename(u"away"_s, key));
        QVERIFY(world.click(u"tryAgain"_s));
        QTRY_VERIFY(world.accounts.status() != AccountController::Unavailable);
        QTRY_COMPARE(world.conversations.rowCount(), 2);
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

    void aFileIsSavedAndFoundAgainFromItsMenu()
    {
        const QTemporaryDir folder;
        Preferences::instance().setFolder(u"downloads"_s, QUrl::fromLocalFile(folder.path()));
        QStringList shown;
        MessageModel::setFolderOpener([&](const QString &path) { shown.append(QFileInfo(path).fileName()); });
        World world;
        QVERIFY(world.open());
        const auto openMenu = [&] {
            const QQuickItem *list = world.find(u"messageList"_s);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({130, list->height() - 60}).toPoint());
            return QTest::qWaitFor([&] { return world.find(u"menu reply"_s) != nullptr; });
        };
        QVERIFY(openMenu());
        QVERIFY(!world.find(u"menu save"_s) && !world.find(u"menu showInFolder"_s));
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"messageMenu"_s));

        // One that was saved on another day is known by its name and size.
        QFile old(QDir(folder.path()).filePath(u"Báo cáo.docx"_s));
        QVERIFY(old.open(QFile::WriteOnly) && old.write(QByteArray(4000, 'x')) == 4000);
        old.close();
        world.core->tellFakeServer(u"send other"_s, u"share.file:{\"title\":\"Báo cáo.docx\",\"href\":\"https://f.zdn.vn/1\",\"params\":{\"fileSize\":4000}}"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTest::qWait(200);
        QVERIFY(openMenu());
        QVERIFY(world.find(u"menu save"_s) && world.find(u"menu open"_s) && world.find(u"menu keep"_s));
        world.picture(u"file-menu"_s);
        QVERIFY(world.click(u"menu showInFolder"_s));
        QTRY_COMPARE(shown, QStringList{u"Báo cáo.docx"_s});
        // The card says so itself, and leads there.
        QVERIFY(world.messages.index(0).data(MessageModel::SavedRole).toBool());
        QTRY_VERIFY(!world.find(u"messageMenu"_s));
        QVERIFY(world.click(u"cardFolder"_s));
        QTRY_COMPARE(shown.size(), 2);
        shown.removeLast();
        QTest::qWait(150);
        world.picture(u"file-here"_s);

        // What is not here yet is fetched first, and only once.
        QImage picture(600, 900, QImage::Format_RGB32);
        picture.fill(Qt::darkCyan);
        const QString kept = world.ownFolder.filePath(u"cao.png"_s);
        QVERIFY(picture.save(kept));
        world.core->tellFakeServer(u"offer file"_s, u"cao.png:"_s + kept);
        world.core->tellFakeServer(u"send pictures"_s, u"cao.png@600x900"_s);
        QTRY_COMPARE(world.messages.rowCount(), 3);
        QTest::qWait(300);
        QVERIFY(openMenu());
        QVERIFY(!world.find(u"menu open"_s));
        QVERIFY(world.click(u"menu showInFolder"_s));
        QTRY_COMPARE(shown.size(), 2);
        QTRY_VERIFY(!world.find(u"messageMenu"_s));
        QVERIFY(openMenu());
        QVERIFY(world.click(u"menu showInFolder"_s));
        QTRY_COMPARE(shown.size(), 3);
        QCOMPARE(shown[2], shown[1]);
        QCOMPARE(QDir(folder.path()).entryList(QDir::Files).size(), 2);

        QSignalSpy forwarded(&world.messages, &MessageModel::forwarded);
        QTRY_VERIFY(!world.find(u"messageMenu"_s));
        QVERIFY(openMenu());
        QVERIFY(world.click(u"menu keep"_s));
        QTRY_COMPARE(forwarded.size(), 1);
        MessageModel::setFolderOpener({});
        Preferences::instance().setProperty("downloads", QString());
        QCOMPARE(world.warnings, QStringList());
    }

    void aMessageCanBeAnsweredReactedToAndRemoved()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"send other"_s, u"share.file:{\"title\":\"Lịch trình Đà Lạt.pdf\",\"href\":\"https://f.zdn.vn/1\",\"params\":{\"fileSize\":880640}}"_s);
        world.core->tellFakeServer(u"react"_s, u"/-heart"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTRY_VERIFY(world.find(u"reactions"_s));

        // Answering: chosen from the menu, given up with Escape, chosen again and sent.
        const auto openMenu = [&] {
            const QQuickItem *list = world.find(u"messageList"_s);
            const QPoint place = list->mapToScene({200, list->height() - 60}).toPoint();
            QTest::mouseMove(&world.view, place);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, place);
            return QTest::qWaitFor([&] { return world.find(u"menu reply"_s) != nullptr; });
        };
        QVERIFY(openMenu());
        QVERIFY(!world.find(u"menu recall"_s));
        world.picture(u"menu"_s);
        QVERIFY(world.click(u"menu reply"_s));
        QTRY_COMPARE(world.text(u"answering"_s), u"Trả lời Đỗ Ngọc Ánh"_s);
        QTRY_COMPARE(world.view.focusObject(), world.find(u"input"_s));
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"answering"_s));
        QVERIFY(openMenu());
        QVERIFY(world.click(u"menu reply"_s));
        QTRY_VERIFY(world.find(u"answering"_s));
        world.insert(u"Đẹp quá, chỗ này ở đâu vậy?"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.messages.rowCount(), 3);
        QCOMPARE(world.messages.index(0).data(MessageModel::QuoteTextRole), u"Tệp: Lịch trình Đà Lạt.pdf"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QVERIFY(!world.find(u"answering"_s));

        // Our own message: a reaction, taking it back, and removing it.
        QVERIFY(openMenu());
        QVERIFY(world.find(u"menu recall"_s));
        QVERIFY(world.click(u"react /-strong"_s));
        const auto reactions = [&] { return world.messages.index(0).data(MessageModel::ReactionsRole).toList(); };
        QTRY_COMPARE(reactions().size(), 1);
        QVERIFY(reactions()[0].toMap()[u"mine"_s].toBool());
        world.picture(u"rich"_s);
        QVERIFY(openMenu());
        QVERIFY(world.click(u"react /-strong"_s));
        QTRY_COMPARE(reactions().size(), 0);
        QVERIFY(openMenu());
        QVERIFY(world.click(u"menu recall"_s));
        QTRY_VERIFY(world.messages.index(0).data(MessageModel::RecalledRole).toBool());
        QTRY_VERIFY(!world.find(u"messageMenu"_s));
        const QQuickItem *list = world.find(u"messageList"_s);
        QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({200, list->height() - 60}).toPoint());
        QTRY_VERIFY(world.find(u"menu hide"_s));
        QVERIFY(!world.find(u"menu reply"_s));
        QVERIFY(world.click(u"menu hide"_s));
        QVERIFY(world.click(u"confirmHide"_s));
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QCOMPARE(world.warnings, QStringList());
    }

    void cardsPlacesAndNoticesAreShown()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"send other"_s, u"chat.location.new:{\"description\":\"1 Tràng Tiền, Hoàn Kiếm, Hà Nội\",\"params\":{\"latitude\":\"21.02\",\"longitude\":\"105.85\"}}"_s);
        QFile page(world.ownFolder.filePath(u"page"_s));
        QVERIFY(page.open(QFile::WriteOnly));
        page.write("<p id=\"bank_bin\">970400</p><div id=\"vw_card\"><p class=\"normal_text\">Ngân hàng Mẫu</p>"
                   "<p class=\"number_text\">100000000001</p></div>");
        page.close();
        world.core->tellFakeServer(u"send bank card"_s, page.fileName());
        world.core->tellFakeServer(u"send reminder"_s, u"%1:Họp dự án, phòng lớn"_s.arg(QDateTime::currentMSecsSinceEpoch() + 3600 * 1000));
        world.core->tellFakeServer(u"send other"_s, u"chat.recommended:{\"action\":\"recommened.user\",\"title\":\"Lê Phượng\",\"href\":\"https://zalo.me/x\",\"params\":\"1000003\"}"_s);
        QTRY_COMPARE(world.messages.rowCount(), 5);
        QCOMPARE(world.messages.index(0).data(MessageModel::DetailRole), u"Danh thiếp"_s);
        QTRY_COMPARE(world.text(u"bankNumber"_s), u"100000000001"_s);
        QVERIFY(world.click(u"copyNumber"_s));
        QCOMPARE(QGuiApplication::clipboard()->text(), u"100000000001"_s);
        QTest::qWait(60);
        world.picture(u"cards"_s);
        // The newest one is a card of someone we know.
        const QQuickItem *list = world.find(u"messageList"_s);
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, list->mapToScene({140, list->height() - 60}).toPoint());
        QTRY_COMPARE(world.text(u"personName"_s), u"Lê Phượng"_s);
        QVERIFY(world.click(u"personWrite"_s));
        QTRY_COMPARE(world.messages.conversationKey(), u"d:1000003"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aNumberOfAPhoneInAMessageCanBeCopiedOrLookedFor()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"stranger"_s, u"1000009:0900000009:Bùi Gia Hân"_s);
        world.core->tellFakeServer(u"write"_s, u"0900 000 009 la so cua Han"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        const auto clickNumber = [&] {
            QList<QQuickItem *> items{world.view.contentItem()};
            while (!items.isEmpty()) {
                const QQuickItem *item = items.takeLast();
                if (item->isVisible() && item->objectName() == u"words" && item->property("text").toString().contains(u"phone:0900000009"_s)) {
                    const QPoint place = item->mapToScene({30, 10}).toPoint();
                    QTest::mouseMove(&world.view, place);
                    QTest::mouseClick(&world.view, Qt::LeftButton, {}, place);
                    return true;
                }
                items.append(item->childItems());
            }
            return false;
        };
        QTRY_VERIFY(clickNumber());
        QTRY_VERIFY(world.find(u"menu copyPhone"_s));
        QTest::qWait(100);
        world.picture(u"phone-menu"_s);
        QVERIFY(world.click(u"menu copyPhone"_s));
        QCOMPARE(QGuiApplication::clipboard()->text(), u"0900000009"_s);
        QTRY_VERIFY(!world.find(u"menu copyPhone"_s));
        QTest::qWait(500); // Or it is a double click.
        QVERIFY(clickNumber());
        QVERIFY(world.click(u"menu findPhone"_s));
        QTRY_COMPARE(world.text(u"personName"_s), u"Bùi Gia Hân"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aPartOfAMessageCanBeMarkedAndUsed()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"write"_s, u"1000002:The meeting is moved to nine, see https://example.com/plan for the rest of the plan and bring your notes please"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        const auto words = [&]() -> QQuickItem * {
            QList<QQuickItem *> items{world.view.contentItem()};
            while (!items.isEmpty()) {
                QQuickItem *item = items.takeLast();
                if (item->isVisible() && item->objectName() == u"words" && item->property("text").toString().startsWith(u"The meeting"_s))
                    return item;
                items.append(item->childItems());
            }
            return nullptr;
        };
        QTRY_VERIFY(words());
        QTest::qWait(100);
        QVERIFY(words()->property("lineCount").toInt() > 1);
        const auto drag = [&](QPointF from, QPointF to) {
            const QPoint first = words()->mapToScene(from).toPoint(), last = words()->mapToScene(to).toPoint();
            QTest::mousePress(&world.view, Qt::LeftButton, {}, first);
            for (int step = 1; step <= 6; ++step)
                QTest::mouseMove(&world.view, first + (last - first) * step / 6, 10);
            QTest::mouseRelease(&world.view, Qt::LeftButton, {}, last);
        };
        const QQuickItem *list = world.find(u"messageList"_s);
        const qreal before = list->property("contentY").toReal();
        drag({0, 8}, {words()->width() / 2, words()->height() - 8});
        const QString marked = list->property("marked").toString();
        QVERIFY2(marked.startsWith(u"The meeting is moved to nine, see https://example.com/plan"_s) && !marked.endsWith(u"please"_s), qPrintable(marked));
        QCOMPARE(list->property("contentY").toReal(), before); // The list has not moved along.
        // What stands in for the text looks the same.
        const QQuickItem *marks = world.find(u"marks"_s);
        QVERIFY(marks);
        QCOMPARE(marks->property("lineCount").toInt(), words()->property("lineCount").toInt());
        QVERIFY(qAbs(marks->property("contentHeight").toReal() - words()->height()) <= 1);
        world.press(Qt::Key_C, Qt::ControlModifier);
        QCOMPARE(QGuiApplication::clipboard()->text(), marked);
        // Seen, though the input keeps the focus. Between the lines there is no letter.
        const QImage seen = world.view.grabWindow();
        if (const QString target = qEnvironmentVariable("SCREENSHOTS"); !target.isEmpty())
            seen.save(QDir(target).filePath(u"marked.png"_s));
        const QPoint inside = words()->mapToScene({30, 1}).toPoint(), outside = words()->mapToScene({words()->property("contentWidth").toReal() - 4, words()->height() - 1}).toPoint();
        QVERIFY(seen.pixelColor(inside * seen.devicePixelRatio()) != seen.pixelColor(outside * seen.devicePixelRatio()));

        // Only what can be done with a part.
        const auto menuAt = [&](QPointF place) { QTest::mouseClick(&world.view, Qt::RightButton, {}, words()->mapToScene(place).toPoint()); };
        QTest::mouseDClick(&world.view, Qt::LeftButton, {}, words()->mapToScene({50, 8}).toPoint());
        QCOMPARE(list->property("marked").toString(), u"meeting"_s);
        menuAt({50, 8});
        QTRY_VERIFY(world.find(u"menu copyPart"_s));
        QVERIFY(!world.find(u"menu reply"_s));
        QTest::qWait(100);
        world.picture(u"marked-menu"_s);
        QVERIFY(world.click(u"menu copyPart"_s));
        QCOMPARE(QGuiApplication::clipboard()->text(), u"meeting"_s);
        QTest::mouseDClick(&world.view, Qt::LeftButton, {}, words()->mapToScene({50, 8}).toPoint());
        menuAt({50, 8});
        QVERIFY(world.click(u"menu translatePart"_s));
        QTRY_COMPARE(world.text(u"translated"_s), u"vi: meeting"_s);
        QTest::mouseDClick(&world.view, Qt::LeftButton, {}, words()->mapToScene({50, 8}).toPoint());
        menuAt({50, 8});
        QVERIFY(world.click(u"menu forwardPart"_s));
        QTRY_VERIFY(world.find(u"recipientSearch"_s));
        world.press(Qt::Key_Escape);

        QTRY_VERIFY(!world.find(u"recipientSearch"_s));
        // A click takes the marks away, and the menu is that of the whole message again.
        QTest::qWait(300);
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, words()->mapToScene({50, 8}).toPoint());
        QCOMPARE(list->property("marked").toString(), QString());
        QVERIFY(!world.find(u"marks"_s));
        menuAt({50, 8});
        QTRY_VERIFY(world.find(u"menu reply"_s));
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"menu reply"_s));
        // Also a click beside the words.
        QTest::mouseDClick(&world.view, Qt::LeftButton, {}, words()->mapToScene({50, 8}).toPoint());
        QVERIFY(world.find(u"marks"_s));
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, list->mapToScene({list->width() - 60, 40}).toPoint());
        QVERIFY(!world.find(u"marks"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aBillToSplitSaysWhatEachPays()
    {
        World world;
        QVERIFY(world.open());
        const auto text = [](const QJsonObject &object) { return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact)); };
        const QJsonObject about{{u"reason"_s, u"Trà sữa chiều nay"_s}, {u"money"_s, 166667}};
        const QJsonObject params{{u"customMsg"_s, QJsonObject{{u"msg"_s, QJsonObject{{u"vi"_s, u"[Yêu cầu chia tiền nhóm]"_s}}}}},
                                 {u"pcItem"_s, QJsonObject{{u"bundle_data"_s, text({{u"card_info"_s, about}})}}}};
        world.core->tellFakeServer(u"send other"_s, u"chat.webcontent:"_s + text({{u"action"_s, u"zinstant.split_bill_card"_s}, {u"params"_s, text(params)}}));
        QTRY_COMPARE(world.text(u"bannerTitle"_s), u"Đỗ Ngọc Ánh yêu cầu chia tiền nhóm"_s);
        QVERIFY2(world.text(u"bannerDetail"_s).startsWith(u"Mỗi người trả 166.667 ₫\nTrà sữa chiều nay\n"_s), qPrintable(world.text(u"bannerDetail"_s)));
        QTest::qWait(100);
        world.picture(u"bill"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aPageWithATitleOfSeveralLinesStaysInItsCard()
    {
        World world;
        QVERIFY(world.open());
        const QJsonObject params{{u"mediaTitle"_s, u"\"Việc của em, ai làm mà chẳng được!\"\n\nSếp nói vậy lúc ký đơn nghỉ việc của một người rất chăm"_s}};
        const QJsonObject content{{u"title"_s, u"https://example.com/share/v/1"_s}, {u"href"_s, u"https://example.com/share/v/1"_s},
                                  {u"params"_s, QString::fromUtf8(QJsonDocument(params).toJson(QJsonDocument::Compact))}};
        world.core->tellFakeServer(u"send other"_s, u"chat.link:"_s + QString::fromUtf8(QJsonDocument(content).toJson(QJsonDocument::Compact)));
        QTRY_VERIFY(world.find(u"cardTitle"_s));
        QTest::qWait(100);
        world.picture(u"link-lines"_s);
        const QQuickItem *title = world.find(u"cardTitle"_s);
        QCOMPARE(title->property("lineCount").toInt(), 1);
        QVERIFY(title->height() < 30);
        QCOMPARE(world.warnings, QStringList());
    }

    void whatHappenedToEveryoneStandsInTheMiddle()
    {
        World world;
        QVERIFY(world.open());
        const auto send = [&](const QString &kind, const QJsonObject &params) {
            const QJsonObject content{{u"title"_s, u"An đã xóa một nhắc hẹn"_s}, {u"params"_s, params}};
            world.core->tellFakeServer(u"send other"_s, kind + u':' + QString::fromUtf8(QJsonDocument(content).toJson(QJsonDocument::Compact)));
        };
        send(u"chat.ecard"_s, {});
        world.core->tellFakeServer(u"send reminder"_s, u"%1:Họp dự án"_s.arg(QDateTime::currentMSecsSinceEpoch() + 3600 * 1000));
        const QJsonObject words{{u"vi"_s, u"Nhắc hẹn: %1$s – %2$s"_s}};
        const QJsonArray marked{QJsonObject{{u"dpn"_s, u"Họp dự án"_s}}, QJsonObject{{u"dpn"_s, u"Hôm nay lúc 10:00"_s}}};
        send(u"chat.webcontent"_s, {{u"customMsg"_s, QJsonObject{{u"msg"_s, words}, {u"highLightsV2"_s, marked}}}});
        QTRY_COMPARE(world.messages.rowCount(), 4);
        QTRY_COMPARE(world.text(u"bannerTitle"_s), u"Nhắc hẹn: Họp dự án"_s);
        QTest::qWait(100);
        world.picture(u"banners"_s);
        const QQuickItem *title = world.find(u"bannerTitle"_s);
        const QQuickItem *list = world.find(u"messageList"_s);
        QVERIFY(qAbs(title->mapToItem(list, QPointF(title->width() / 2, 0)).x() - list->width() / 2) < 2);
        // Whoever wrote before is not said to have written this.
        QVERIFY(world.messages.index(3).data(MessageModel::LastInGroupRole).toBool());
        // The time of what happened together is told once.
        QVERIFY(!world.messages.index(2).data(MessageModel::LastInGroupRole).toBool());
        QVERIFY(world.messages.index(0).data(MessageModel::LastInGroupRole).toBool());
        // The remark is within its frame.
        world.core->tellFakeServer(u"send other"_s, u"chat.ecard:{\"title\":\"An đã xóa một nhắc hẹn\"}"_s);
        QTRY_COMPARE(world.messages.rowCount(), 5);
        QTest::qWait(100);
        const QQuickItem *remark = nullptr;
        QList<QQuickItem *> items{world.view.contentItem()};
        while (!items.isEmpty() && !remark) {
            const QQuickItem *item = items.takeLast();
            if (item->isVisible() && item->objectName() == u"words" && item->property("text").toString().startsWith(u"An đã"_s))
                remark = item;
            items.append(item->childItems());
        }
        QVERIFY(remark && remark->x() >= 0 && remark->x() + remark->width() <= remark->parentItem()->width());
        world.picture(u"banners"_s);
        QVERIFY(world.click(u"bannerAction"_s));
        QTRY_VERIFY(world.find(u"board"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void whatWasRemovedCanBeBroughtBack()
    {
        World world;
        QVERIFY(world.open());
        Preferences::instance().setProperty("showRemoved", true);
        world.core->tellFakeServer(u"write"_s, u"để rồi xóa"_s);
        QTRY_COMPARE(world.newestBody(), u"để rồi xóa"_s);
        const int before = world.messages.rowCount();
        const auto remove = [&] {
            const QQuickItem *list = world.find(u"messageList"_s);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({100, list->height() - 50}).toPoint());
            return world.click(u"menu hide"_s) && world.click(u"confirmHide"_s);
        };
        QVERIFY(remove());
        QTRY_COMPARE(world.newestBody(), u"Bạn đã xóa tin này"_s);
        QCOMPARE(world.messages.rowCount(), before);
        QVERIFY(!world.messages.index(0).data(MessageModel::RevealableRole).toBool());
        QTRY_COMPARE(world.text(u"bringBack"_s), u"Khôi phục"_s);
        QTest::qWait(60);
        world.picture(u"removed"_s);
        QVERIFY(world.click(u"bringBack"_s));
        QTRY_COMPARE(world.newestBody(), u"để rồi xóa"_s);
        // Without the choice it is out of sight, and comes back with it. Nothing is lost.
        Preferences::instance().setProperty("showRemoved", false);
        QVERIFY(remove());
        QTRY_COMPARE(world.messages.rowCount(), before - 1);
        QVERIFY(!world.find(u"bringBack"_s));
        Preferences::instance().setProperty("showRemoved", true);
        QTRY_COMPARE(world.messages.rowCount(), before);
        QCOMPARE(world.newestBody(), u"Bạn đã xóa tin này"_s);
        QVERIFY(world.click(u"bringBack"_s));
        QTRY_COMPARE(world.newestBody(), u"để rồi xóa"_s);
        Preferences::instance().reset();
        Preferences::instance().setProperty("language", u"vi"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aButtonClosesWhatItHasOpened()
    {
        World world;
        QVERIFY(world.open());
        // The button that opens it, and something in what it opens.
        const auto twice = [&](const QString &button, const QString &inside) {
            for (int round = 0; round < 2; ++round) {
                if (!world.click(button) || !QTest::qWaitFor([&] { return world.find(inside) != nullptr; }))
                    return false;
                const QQuickItem *item = world.find(button);
                QTest::mouseClick(&world.view, Qt::LeftButton, {}, item->mapToScene({item->width() / 2, item->height() / 2}).toPoint());
                QTest::qWait(200);
                if (world.find(inside))
                    return false;
            }
            return true;
        };
        QVERIFY(twice(u"chooseSticker"_s, u"tab-emoji"_s));
        QVERIFY(twice(u"chooseEmoji"_s, u"tab-emoji"_s));
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"page looks"_s));
        QVERIFY(twice(u"language"_s, u"menu language vi"_s));
        QVERIFY(world.click(u"page calls"_s));
        for (const QString &sort : {u"microphone"_s, u"loudspeaker"_s, u"camera"_s})
            QVERIFY2(twice(u"choose "_s + sort, u"menu "_s + sort + u" 0"_s), qPrintable(sort));
        // Another one opens at once.
        QVERIFY(world.click(u"choose microphone"_s));
        QTRY_VERIFY(world.find(u"menu microphone 0"_s));
        const QQuickItem *next = world.find(u"choose camera"_s);
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, next->mapToScene({next->width() / 2, next->height() / 2}).toPoint());
        QTRY_VERIFY(world.find(u"menu camera 0"_s) && !world.find(u"menu microphone 0"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void theSidesCanBePulled()
    {
        World world;
        QVERIFY(world.open());
        const auto pull = [&](const QString &name, int way) {
            const QQuickItem *edge = world.find(name);
            const QPoint at = edge->mapToScene({edge->width() / 2, 300}).toPoint();
            QTest::mousePress(&world.view, Qt::LeftButton, {}, at);
            QTest::mouseMove(&world.view, at + QPoint(way / 2, 0));
            QTest::mouseMove(&world.view, at + QPoint(way, 0));
            QTest::mouseRelease(&world.view, Qt::LeftButton, {}, at + QPoint(way, 0));
        };
        const auto width = [&](const QString &name) { return Preferences::instance().property(name.toLatin1().constData()).toInt(); };
        const auto left = [&] { return world.find(u"messageList"_s)->mapToScene({}).x(); };
        const qreal before = left();
        pull(u"listEdge"_s, 60);
        QCOMPARE(width(u"listWidth"_s), 380);
        QCOMPARE(left(), before + 60);
        pull(u"listEdge"_s, -900);
        QCOMPARE(width(u"listWidth"_s), 220);
        const QQuickItem *edge = world.find(u"listEdge"_s);
        QTest::mouseDClick(&world.view, Qt::LeftButton, {}, edge->mapToScene({edge->width() / 2, 300}).toPoint());
        QCOMPARE(width(u"listWidth"_s), 320);
        QVERIFY(world.click(u"showDetails"_s));
        QTRY_VERIFY(world.find(u"panelEdge"_s));
        pull(u"panelEdge"_s, -80);
        QCOMPARE(width(u"panelWidth"_s), 380);
        QTest::qWait(60);
        const QQuickItem *title = world.find(u"title"_s);
        QVERIFY(title->mapToScene({title->width(), 0}).x() <= world.find(u"startVideoCall"_s)->mapToScene({}).x());
        world.picture(u"wide-panel"_s);
        Preferences::instance().reset();
        Preferences::instance().setProperty("language", u"vi"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aLoginPageThatWasNotFinishedIsMadeAgain()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"me"_s));
        QVERIFY(world.click(u"addAccount"_s));
        QTRY_VERIFY(world.find(u"codeHint"_s));
        QTRY_COMPARE(world.login.state(), LoginController::WaitingScan);
        // As if something had come in between.
        QQuickItem *page = world.find(u"loginPage"_s);
        QPointer<QQuickItem> first = page;
        page->setProperty("begun", false);
        QTRY_VERIFY_WITH_TIMEOUT(!first, 3000);
        QTRY_VERIFY(world.find(u"loginPage"_s) && world.find(u"loginPage"_s)->property("begun").toBool());
        QTRY_COMPARE(world.login.state(), LoginController::WaitingScan);
        QTest::qWait(1200);
        QVERIFY(world.find(u"loginPage"_s)->property("begun").toBool());
        QVERIFY(world.click(u"back"_s));
        QTRY_VERIFY(world.find(u"conversations"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void callsStandInTheConversation()
    {
        World world;
        QVERIFY(world.open());
        const auto send = [&](const QString &action, const QString &params) {
            world.core->tellFakeServer(u"send other"_s, u"chat.recommended:{\"action\":\"recommened."_s + action + u"\",\"params\":"_s + params + u'}');
        };
        send(u"calltime"_s, u"{\"isCaller\":0,\"calltype\":1,\"duration\":75}"_s);
        QTRY_COMPARE(world.text(u"callTitle"_s), u"Cuộc gọi video"_s);
        QCOMPARE(world.text(u"callDetail"_s), u"Gọi đến · 1:15"_s);
        send(u"misscall"_s, u"{\"isCaller\":0,\"calltype\":0,\"duration\":0,\"reason\":2}"_s);
        QTRY_COMPARE(world.messages.index(0).data(MessageModel::NameRole).toString(), u"Cuộc gọi nhỡ"_s);
        QVERIFY(world.messages.index(0).data(MessageModel::DetailRole).toString().isEmpty());
        QTest::qWait(60);
        world.picture(u"calls-in-conversation"_s);
        QVERIFY(world.find(u"callBack"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aVoiceMessageIsHeardAndRead()
    {
        World world;
        QVERIFY(world.open());
        // One second of silence, sixteen thousand times a second.
        QByteArray recording;
        const QByteArray frame = QByteArray::fromHex("fff1604001bffc00c800802380");
        for (int n = 0; n < 16 * 6; ++n)
            recording.append(frame);
        const QString path = world.ownFolder.filePath(u"voice"_s);
        QFile file(path);
        QVERIFY(file.open(QFile::WriteOnly));
        file.write(recording);
        file.close();
        world.core->tellFakeServer(u"send voice"_s, path);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTRY_VERIFY(world.find(u"playVoice"_s));
        QVERIFY(world.click(u"playVoice"_s));
        QTRY_COMPARE(world.text(u"playVoice"_s), u"Tạm dừng"_s);
        world.picture(u"voice-playing"_s);
        QVERIFY(world.click(u"playVoice"_s));
        QTRY_COMPARE(world.text(u"playVoice"_s), u"Nghe tin thoại"_s);

        world.core->tellFakeServer(u"say"_s, u""_s);
        QVERIFY(world.click(u"readVoice"_s));
        QTRY_COMPARE(world.text(u"toast"_s), u"Không nghe ra chữ nào trong tin này."_s);
        world.core->tellFakeServer(u"say"_s, u"Chiều nay họp lúc hai giờ nhé, nhớ mang theo bản in"_s);
        QVERIFY(world.click(u"readVoice"_s));
        QTRY_COMPARE(world.text(u"voiceWords"_s), u"Chiều nay họp lúc hai giờ nhé, nhớ mang theo bản in"_s);
        QTRY_VERIFY(!world.find(u"readVoice"_s));
        world.picture(u"voice-read"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aTextIsSentLater()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(!world.find(u"sendLater"_s) && !world.find(u"laterCount"_s));
        world.find(u"input"_s)->forceActiveFocus();
        world.insert(u"Nhớ mang theo hợp đồng nhé"_s);
        QVERIFY(world.click(u"sendLater"_s));
        QTRY_VERIFY(world.find(u"laterTime"_s));
        world.find(u"laterTime"_s)->setProperty("text", u"25:00"_s);
        QVERIFY(!world.find(u"confirmLater"_s)->isEnabled());
        world.find(u"laterDay"_s)->setProperty("text", u"1/2/"_s + QString::number(QDate::currentDate().year() + 1));
        world.find(u"laterTime"_s)->setProperty("text", u"8:00"_s);
        world.picture(u"later-dialog"_s);
        QVERIFY(world.click(u"confirmLater"_s));
        QTRY_COMPARE(world.text(u"laterCount"_s), u"1 tin chờ gửi"_s);
        QCOMPARE(world.text(u"input"_s), QString());
        QCOMPARE(world.messages.rowCount(), 1);

        world.messages.send(u"Chúc ngủ ngon"_s, 0, {}, {}, QDateTime::currentMSecsSinceEpoch() - 3600 * 1000);
        QTRY_COMPARE(world.text(u"laterCount"_s), u"1 tin đã lỡ giờ gửi"_s);
        QVERIFY(world.click(u"laterCount"_s));
        QTRY_VERIFY(world.find(u"sendNow"_s));
        world.picture(u"later"_s);
        // The one that was missed is no longer wanted, and the other one goes at once.
        for (int n = 0; n < 2; ++n) {
            const int before = world.find(u"laterCount"_s) ? 1 : 0;
            QCOMPARE(before, 1);
            QVERIFY(world.click(u"sendNow"_s));
            QTRY_COMPARE(world.messages.rowCount(), 2 + n);
        }
        QTRY_VERIFY(!world.find(u"laterCount"_s));
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        world.messages.setConversationKey(u"d:1000003"_s);
        world.messages.send(u"x"_s, 0, {}, {}, QDateTime::currentMSecsSinceEpoch() + 3600 * 1000);
        QTRY_VERIFY(world.find(u"laterCount"_s));
        QVERIFY(world.click(u"laterCount"_s));
        QVERIFY(world.click(u"sure dropLater"_s));
        QVERIFY(world.click(u"yes dropLater"_s));
        QTRY_VERIFY(!world.find(u"laterCount"_s));
        QCOMPARE(world.messages.rowCount(), 1);
        QCOMPARE(world.warnings, QStringList());
    }

    void remindersAreMadeAndRemoved()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(!world.find(u"nextReminder"_s));
        QVERIFY(world.click(u"remind"_s));
        QTRY_VERIFY(world.find(u"reminderTitle"_s));
        QVERIFY(!world.find(u"createReminder"_s)->isEnabled());
        world.insert(u"Họp dự án, phòng lớn"_s);
        const QString nextYear = QString::number(QDate::currentDate().year() + 1);
        world.find(u"reminderDay"_s)->setProperty("text", u"1/2/"_s + nextYear);
        world.find(u"reminderTime"_s)->setProperty("text", u"25:00"_s);
        QVERIFY(!world.find(u"createReminder"_s)->isEnabled());
        world.find(u"reminderTime"_s)->setProperty("text", u"9:00"_s);
        QVERIFY(world.click(u"option 2"_s));
        world.picture(u"reminder-new"_s);
        QVERIFY(world.click(u"createReminder"_s));
        QTRY_COMPARE(world.text(u"nextReminder"_s), u"Họp dự án, phòng lớn"_s);
        QTRY_VERIFY(!world.find(u"reminderTitle"_s));

        // It is changed.
        QVERIFY(world.click(u"nextReminder"_s));
        QVERIFY(world.click(u"changeReminder"_s));
        QTRY_COMPARE(world.find(u"reminderTitle"_s)->property("text").toString(), u"Họp dự án, phòng lớn"_s);
        QCOMPARE(world.find(u"reminderTime"_s)->property("text").toString(), u"09:00"_s);
        world.find(u"reminderTitle"_s)->setProperty("text", u"Họp dự án, phòng nhỏ"_s);
        world.picture(u"reminder-change"_s);
        QVERIFY(world.click(u"createReminder"_s));
        QTRY_COMPARE(world.text(u"nextReminder"_s), u"Họp dự án, phòng nhỏ"_s);
        QTRY_VERIFY(!world.find(u"reminderTitle"_s));

        // Someone else makes an earlier one.
        world.core->tellFakeServer(u"remind"_s, u"%1:Gọi khách hàng"_s.arg(QDateTime::currentMSecsSinceEpoch() + 3600 * 1000));
        QTRY_COMPARE(world.text(u"nextReminder"_s), u"Gọi khách hàng"_s);
        QVERIFY(world.click(u"nextReminder"_s));
        QTRY_VERIFY(world.find(u"removeReminder"_s));
        world.picture(u"reminders"_s);
        QVERIFY(world.click(u"sure removeReminder"_s));
        QVERIFY(world.click(u"yes removeReminder"_s));
        QTRY_VERIFY(!world.find(u"nextReminder"_s) || !world.find(u"removeReminder"_s)
                    || world.find(u"nextReminder"_s)->parentItem()->parentItem()->property("others").toInt() == 0);
        world.press(Qt::Key_Escape);

        // Another conversation has none.
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_VERIFY(!world.find(u"nextReminder"_s));

        // In a group everybody says whether they come.
        world.core->tellFakeServer(u"write in group"_s, u"Mai họp nhé"_s);
        QTRY_COMPARE(world.conversations.rowCount(), 3);
        world.messages.setConversationKey(u"g:9000001"_s);
        QVERIFY(world.click(u"remind"_s));
        QTRY_VERIFY(world.find(u"reminderTitle"_s));
        world.insert(u"Họp lớp"_s);
        QVERIFY(world.click(u"createReminder"_s));
        QTRY_COMPARE(world.text(u"nextReminder"_s), u"Họp lớp"_s);
        QTRY_VERIFY(!world.find(u"reminderTitle"_s));
        QVERIFY(world.click(u"nextReminder"_s));
        QVERIFY(world.click(u"reminderYes"_s));
        QTRY_COMPARE(world.find(u"reminderYes"_s)->property("text").toString(), u"Tham gia · 1"_s);
        // And who it is.
        QTRY_VERIFY(world.find(u"reminderWho"_s) && world.text(u"reminderWho"_s).startsWith(u"Tham gia: "_s));
        world.picture(u"reminder-answers"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void conversationsArePinnedSilencedAndLabelled()
    {
        World world;
        world.core->tellFakeServer(u"labels"_s, u"[{\"id\": 1, \"text\": \"Công việc\", \"color\": \"#4763b8\", \"conversations\": []}, "
                                                u"{\"id\": 2, \"text\": \"Gia đình\", \"color\": \"#1f8a4c\", \"offset\": 1, \"conversations\": [\"u1000002\"]}]"_s);
        QVERIFY(world.open());
        QTRY_VERIFY(world.find(u"tab label"_s));
        const auto openMenu = [&](int row) {
            const QQuickItem *list = world.find(u"conversations"_s);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({120, 34 + row * 70.0}).toPoint());
            return QTest::qWaitFor([&] { return world.find(u"menu pin"_s) != nullptr; });
        };
        const auto of = [&](int row, int role) { return world.conversations.index(row).data(role); };
        QVERIFY(openMenu(1));
        world.picture(u"conversation-menu"_s);
        QVERIFY(world.click(u"menu pin"_s));
        QTRY_COMPARE(of(0, ConversationModel::KeyRole), u"d:1000003"_s);
        QVERIFY(of(0, ConversationModel::PinnedRole).toBool());
        QTRY_VERIFY(!world.find(u"conversationMenu"_s) && !world.find(u"menu pin"_s));

        QVERIFY(openMenu(0));
        QVERIFY(world.click(u"menu mute"_s));
        QVERIFY(world.click(u"menu mute hour"_s));
        QTRY_VERIFY(of(0, ConversationModel::MutedRole).toBool());
        QTRY_VERIFY(!world.find(u"menu mute hour"_s));
        QVERIFY(openMenu(0));
        QVERIFY(world.find(u"menu unmute"_s));
        QVERIFY(world.click(u"menu label"_s));
        QTRY_VERIFY(world.find(u"menu label 1"_s));
        world.picture(u"conversation-labels"_s);
        QVERIFY(world.click(u"menu label 1"_s));
        QTRY_COMPARE(of(0, ConversationModel::LabelRole).toInt(), 1);
        QTest::mouseMove(&world.view, {700, 300});
        world.picture(u"conversations-arranged"_s);

        QVERIFY(world.click(u"tab label"_s));
        QVERIFY(world.click(u"menu show label 2"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 1);
        QCOMPARE(of(0, ConversationModel::KeyRole), u"d:1000002"_s);
        QVERIFY(world.click(u"tab unread"_s));
        QCOMPARE(of(0, ConversationModel::KeyRole), u"d:1000003"_s);
        QVERIFY(world.click(u"tab all"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 2);

        world.core->tellFakeServer(u"refuse"_s, u"1"_s);
        QVERIFY(openMenu(0));
        QVERIFY(world.click(u"menu pin"_s));
        QTRY_COMPARE(world.text(u"toast"_s), u"Không thay đổi được. Hãy kiểm tra kết nối rồi thử lại."_s);
        QVERIFY(of(0, ConversationModel::PinnedRole).toBool());
        QCOMPARE(world.warnings, QStringList());
    }

    void conversationsCanHaveTwoBoxes()
    {
        World world;
        QVERIFY(world.open());
        const auto openMenu = [&](int row) {
            const QQuickItem *list = world.find(u"conversations"_s);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({120, 34 + row * 70.0}).toPoint());
            return QTest::qWaitFor([&] { return world.find(u"menu pin"_s) != nullptr; });
        };
        const auto of = [&](int row, int role) { return world.conversations.index(row).data(role); };
        QVERIFY(!world.find(u"tab aside"_s));
        QVERIFY(openMenu(1));
        QVERIFY(!world.find(u"menu aside"_s));
        QTest::keyClick(&world.view, Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"menu pin"_s));

        world.conversations.setTwoBoxes(true);
        QTRY_VERIFY(world.find(u"tab aside"_s));
        QCOMPARE(world.conversations.rowCount(), 2);
        QVERIFY(openMenu(1));
        QVERIFY(world.click(u"menu aside"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 1);
        QCOMPARE(of(0, ConversationModel::KeyRole), u"d:1000002"_s);
        QCOMPARE(world.conversations.asideUnread(), 1);
        QTRY_VERIFY(!world.find(u"menu pin"_s));
        QTest::mouseMove(&world.view, {700, 300});
        world.picture(u"two-boxes"_s);

        QVERIFY(world.click(u"tab aside"_s));
        QCOMPARE(world.conversations.rowCount(), 1);
        // Until the next frame, the row that was there before still takes the clicks.
        const auto shown = [&] {
            QQuickItem *row = nullptr;
            QMetaObject::invokeMethod(world.find(u"conversations"_s), "itemAtIndex", Q_RETURN_ARG(QQuickItem *, row), Q_ARG(int, 0));
            return row ? row->property("key").toString() : QString();
        };
        QTRY_COMPARE(shown(), u"d:1000003"_s);
        QVERIFY(openMenu(0));
        world.picture(u"aside-menu"_s);
        QVERIFY(world.click(u"menu first"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 0);
        world.picture(u"nothing-aside"_s);
        world.conversations.setTwoBoxes(false);
        QTRY_VERIFY(!world.find(u"tab aside"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 2);
        QCOMPARE(world.warnings, QStringList());
    }

    void aConversationIsMarkedAndCleared()
    {
        World world;
        QVERIFY(world.open());
        const auto openMenu = [&](int row) {
            const QQuickItem *list = world.find(u"conversations"_s);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({120, 34 + row * 70.0}).toPoint());
            return QTest::qWaitFor([&] { return world.find(u"menu pin"_s) != nullptr; });
        };
        const auto of = [&](int row, int role) { return world.conversations.index(row).data(role); };
        QCOMPARE(of(1, ConversationModel::KeyRole), u"d:1000003"_s);
        QVERIFY(openMenu(1));
        QVERIFY(world.click(u"menu read"_s));
        QTRY_COMPARE(of(1, ConversationModel::UnreadRole).toInt(), 0);
        QTRY_VERIFY(!world.find(u"menu pin"_s));
        QVERIFY(openMenu(1));
        QVERIFY(world.click(u"menu unread"_s));
        QTRY_VERIFY(of(1, ConversationModel::MarkedRole).toBool());
        QTRY_VERIFY(!world.find(u"menu pin"_s));
        QTest::mouseMove(&world.view, {700, 300});
        world.picture(u"conversation-marked"_s);
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_VERIFY(!of(1, ConversationModel::MarkedRole).toBool());

        QVERIFY(openMenu(1));
        QVERIFY(world.click(u"menu clear"_s));
        QTRY_VERIFY(world.find(u"confirmClear"_s));
        world.picture(u"conversation-clear"_s);
        QVERIFY(world.click(u"confirmClear"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 1);
        QTRY_COMPARE(world.messages.rowCount(), 0);
        QCOMPARE(world.warnings, QStringList());
    }

    void aHiddenConversationOpensWithFourDigits()
    {
        World world;
        QVERIFY(world.open());
        const auto openMenu = [&](int row) {
            const QQuickItem *list = world.find(u"conversations"_s);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({120, 34 + row * 70.0}).toPoint());
            return QTest::qWaitFor([&] { return world.find(u"menu pin"_s) != nullptr; });
        };
        QCOMPARE(world.messages.conversationKey(), u"d:1000002"_s);
        QVERIFY(openMenu(0));
        QVERIFY(world.click(u"menu hide"_s));
        QTRY_VERIFY(world.find(u"hiddenPinDialog"_s) || world.find(u"newDigits"_s));
        QVERIFY(world.click(u"newDigits"_s));
        world.insert(u"1234"_s);
        QVERIFY(world.click(u"sameDigits"_s));
        world.insert(u"1235"_s);
        QVERIFY(!world.find(u"saveDigits"_s)->isEnabled());
        world.find(u"sameDigits"_s)->setProperty("text", u"1234"_s);
        world.picture(u"hidden-choose"_s);
        QVERIFY(world.click(u"saveDigits"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 1);

        // It was open, so now there is something in front of it.
        QTRY_VERIFY(world.find(u"hiddenDigits"_s));
        QVERIFY(!world.messages.reading());
        world.picture(u"hidden-door"_s);
        QVERIFY(world.click(u"hiddenDigits"_s));
        world.insert(u"9999"_s);
        QTRY_VERIFY(world.find(u"digitsRefused"_s));
        world.find(u"hiddenDigits"_s)->setProperty("text", QString());
        QVERIFY(world.click(u"search"_s));
        world.insert(u"1234"_s);
        QTRY_COMPARE(world.conversations.filter(), u"hidden"_s);
        QTRY_VERIFY(!world.find(u"hiddenDigits"_s));
        QCOMPARE(world.conversations.rowCount(), 1);
        QCOMPARE(world.conversations.index(0).data(ConversationModel::KeyRole), u"d:1000002"_s);
        world.picture(u"hidden-open"_s);

        QVERIFY(world.click(u"changeHiddenPin"_s));
        QVERIFY(world.click(u"oldDigits"_s));
        world.insert(u"1111"_s);
        QVERIFY(world.click(u"newDigits"_s));
        world.insert(u"5678"_s);
        QVERIFY(world.click(u"sameDigits"_s));
        world.insert(u"5678"_s);
        QVERIFY(world.click(u"saveDigits"_s));
        QTRY_COMPARE(world.text(u"digitsProblem"_s), u"Mã không đúng."_s);
        world.find(u"oldDigits"_s)->setProperty("text", u"1234"_s);
        QVERIFY(world.click(u"saveDigits"_s));
        QTRY_VERIFY(!world.find(u"saveDigits"_s));

        QVERIFY(world.click(u"closeHidden"_s));
        QTRY_VERIFY(world.find(u"hiddenDigits"_s));
        QVERIFY(world.conversations.openHidden(u"5678"_s));
        world.view.grabWindow(); // The rows on the screen only follow with the next frame.
        QVERIFY(openMenu(0));
        QVERIFY(world.click(u"menu unhide"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 0);
        QVERIFY(world.click(u"closeHidden"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 2);
        QCOMPARE(world.warnings, QStringList());
    }

    void messagesStayPinnedAboveTheConversation()
    {
        World world;
        QVERIFY(world.open());
        const auto openMenu = [&] {
            const QQuickItem *list = world.find(u"messageList"_s);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({200, list->height() - 40}).toPoint());
            return QTest::qWaitFor([&] { return world.find(u"menu pin"_s) != nullptr; });
        };
        world.core->tellFakeServer(u"write"_s, u"Mã cửa là 1234, ai về sau thì khóa nhé"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        const qint64 first = world.messages.index(0).data(MessageModel::LocalIdRole).toLongLong();
        QVERIFY(!world.find(u"firstPin"_s));
        QTRY_VERIFY(openMenu());
        QVERIFY(world.click(u"menu pin"_s));
        QTRY_COMPARE(world.text(u"firstPin"_s), u"Mã cửa là 1234, ai về sau thì khóa nhé"_s);
        for (int n = 0; n < 40; ++n)
            world.messages.send(u"Tin số %1"_s.arg(n));
        QTRY_COMPARE(world.messages.rowCount(), 42);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QTRY_VERIFY(openMenu());
        QVERIFY(world.click(u"menu pin"_s));
        QTRY_COMPARE(world.text(u"firstPin"_s), u"Tin số 39"_s);

        // The one below leads to its message.
        QVERIFY(world.click(u"allPins"_s));
        QTRY_VERIFY(world.find(u"pin 1"_s));
        world.picture(u"pins"_s);
        QSignalSpy arrived(&world.messages, &MessageModel::arrived);
        QVERIFY(world.click(u"pin 1"_s));
        QTRY_COMPARE(arrived.size(), 1);
        QCOMPARE(arrived[0][0].toLongLong(), first);
        QTRY_VERIFY(!world.find(u"pin 1"_s));
        world.picture(u"pin-found"_s);

        // So does what an answer quotes.
        world.messages.send(u"Nhớ rồi"_s, first);
        QMetaObject::invokeMethod(world.find(u"messageList"_s), "jumpToNewest"); // as after writing
        QTRY_COMPARE(world.messages.index(0).data(MessageModel::BodyRole).toString(), u"Nhớ rồi"_s);
        QVERIFY(world.click(u"quote"_s));
        QTRY_COMPARE(arrived.size(), 2);
        QCOMPARE(arrived[1][0].toLongLong(), first);

        QVERIFY(world.click(u"allPins"_s));
        QVERIFY(world.click(u"sure releasePin"_s));
        QVERIFY(world.click(u"yes releasePin"_s));
        QTRY_VERIFY(!world.find(u"pin 1"_s));
        world.press(Qt::Key_Escape);

        world.messages.openOriginal({.serverId = u"77"_s, .clientId = {}, .kind = MessageKind::Text, .senderName = {}, .text = {}});
        QTRY_COMPARE(world.text(u"toast"_s), u"Tin nhắn này không có trên máy này."_s);
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_VERIFY(!world.find(u"firstPin"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void blockedFriendsAreListed()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-people"_s));
        QVERIFY(world.click(u"people blocked"_s));
        QTRY_COMPARE(world.text(u"nobodyBlocked"_s), u"Bạn chưa chặn người bạn nào."_s);
        QVERIFY(world.click(u"people friends"_s));
        world.contacts.setFilter(u"Ngọc Ánh"_s);
        QTRY_COMPARE(world.contacts.rowCount(), 1);
        QTRY_COMPARE(world.find(u"contacts"_s)->property("contentHeight").toInt(), 56); // It is drawn as well.
        QTest::mouseClick(&world.view, Qt::RightButton, {}, world.find(u"contacts"_s)->mapToScene({120, 28}).toPoint());
        QVERIFY(world.click(u"personBlock"_s));
        QTRY_VERIFY(world.find(u"personBlock"_s) && world.text(u"personBlock"_s) == u"Bỏ chặn"_s);
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"personName"_s));
        QVERIFY(world.click(u"people blocked"_s));
        QTRY_VERIFY(world.find(u"unblock 1000002"_s));
        world.picture(u"blocked"_s);
        QVERIFY(world.click(u"unblock 1000002"_s));
        QTRY_VERIFY(world.find(u"nobodyBlocked"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void nobodyWritesToWhomTheyHaveBlocked()
    {
        World world;
        QVERIFY(world.open());
        QTRY_VERIFY(world.find(u"input"_s));
        QVERIFY(!world.find(u"blockedBar"_s));
        QVERIFY(world.click(u"input"_s));
        world.insert(u"dở dang"_s);
        const auto *finder = world.view.rootObject()->findChild<People *>();
        QVERIFY(finder);
        const_cast<People *>(finder)->act(u"1000002"_s, People::Block);
        QTRY_VERIFY(world.find(u"blockedBar"_s) && !world.find(u"input"_s));
        QCOMPARE(world.text(u"blockedTitle"_s), u"Bạn đã chặn Đỗ Ngọc Ánh"_s);
        world.picture(u"blocked-here"_s);
        const int before = world.messages.rowCount();
        world.press(Qt::Key_Return);
        QTest::qWait(150);
        QCOMPARE(world.messages.rowCount(), before);
        // Somebody else can be written to, and it is known again when one comes back.
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_VERIFY(world.find(u"input"_s) && !world.find(u"blockedBar"_s));
        world.messages.setConversationKey(u"d:1000002"_s);
        QTRY_VERIFY(world.find(u"blockedBar"_s));
        QVERIFY(world.click(u"unblockHere"_s));
        QTRY_VERIFY(world.find(u"input"_s) && !world.find(u"blockedBar"_s));
        QCOMPARE(world.find(u"input"_s)->property("text").toString(), u"dở dang"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aGroupTellsWhoHasSeenAMessage()
    {
        World world;
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        world.messages.send(u"Mai họp lúc 9 giờ nhé"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        world.core->tellFakeServer(u"see in group"_s, u"1000001,1000002"_s);
        QTRY_VERIFY(world.text(u"foot"_s).endsWith(u"1 người đã xem"_s));
        QVERIFY(world.click(u"foot"_s));
        QTRY_COMPARE(world.text(u"seen 1000002"_s), u"Đỗ Ngọc Ánh"_s);
        world.picture(u"seen-by"_s);
        QVERIFY(world.click(u"seen 1000002"_s));
        QTRY_COMPARE(world.text(u"personName"_s), u"Đỗ Ngọc Ánh"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aNameInATextLeadsToThePerson()
    {
        World world;
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        world.messages.send(u"@Đỗ Ngọc Ánh xem giúp mình"_s, 0, {QVariantMap{{u"id"_s, u"1000002"_s}, {u"name"_s, u"Đỗ Ngọc Ánh"_s}}});
        QTRY_VERIFY(world.find(u"words"_s));
        world.picture(u"named"_s);
        const QPoint name = world.find(u"words"_s)->mapToScene({30, 10}).toPoint();
        QTest::mouseMove(&world.view, name);
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, name);
        QTRY_COMPARE(world.text(u"personName"_s), u"Đỗ Ngọc Ánh"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void messagesDisappearAfterSomeDays()
    {
        World world;
        QVERIFY(world.open());
        const auto openMenu = [&] {
            const QQuickItem *list = world.find(u"conversations"_s);
            QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({120, 34}).toPoint());
            return QTest::qWaitFor([&] { return world.find(u"menu lifetime"_s) != nullptr; });
        };
        QVERIFY(openMenu());
        QVERIFY(world.click(u"menu lifetime"_s));
        QTRY_VERIFY(world.find(u"menu lifetime 7"_s));
        world.picture(u"lifetime-menu"_s);
        QVERIFY(world.click(u"menu lifetime 7"_s));
        QTRY_COMPARE(world.text(u"lifetime"_s), u"Tin nhắn mới tự xóa sau 7 ngày"_s);
        world.picture(u"lifetime"_s);
        world.core->tellFakeServer(u"refuse"_s, u"275"_s);
        QTRY_VERIFY(!world.find(u"menu lifetime 7"_s));
        QVERIFY(openMenu());
        QVERIFY(world.click(u"menu lifetime"_s));
        QVERIFY(world.click(u"menu lifetime 1"_s));
        QTRY_VERIFY(world.text(u"toast"_s).startsWith(u"Không bật được ở đây."_s));
        QCOMPARE(world.conversations.lifetimeOf(u"d:1000002"_s), 7);
        QVERIFY(!world.find(u"passing"_s));
        world.core->tellFakeServer(u"write for a day"_s, u"Mai là hết"_s);
        QTRY_VERIFY(world.find(u"passing"_s));
        world.picture(u"passing"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void ourOwnProfileIsChanged()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"me"_s));
        QVERIFY(world.click(u"editOwn"_s));
        const auto field = [&](const QString &name) { return world.find(name)->property("text").toString(); };
        QTRY_VERIFY(world.find(u"ownBirthday"_s));
        QTRY_COMPARE(field(u"ownBirthday"_s), u"01/02/1990"_s);
        world.picture(u"own-profile"_s);
        world.find(u"ownBirthday"_s)->setProperty("text", u"31/02/1990"_s);
        QTRY_VERIFY(!world.find(u"saveOwn"_s)->isEnabled());
        world.find(u"ownBirthday"_s)->setProperty("text", u"3/4/1991"_s);
        world.find(u"ownName"_s)->setProperty("text", u"Minh Anh"_s);
        world.find(u"ownWords"_s)->setProperty("text", u"Đi vắng"_s);
        QVERIFY(world.click(u"option 2"_s));
        world.core->tellFakeServer(u"refuse"_s, u"1"_s);
        QVERIFY(world.click(u"saveOwn"_s));
        QTRY_VERIFY(world.text(u"ownProblem"_s).startsWith(u"Không lưu được."_s));
        QCOMPARE(field(u"ownWords"_s), u"Đi vắng"_s);
        world.core->tellFakeServer(u"refuse"_s, {});
        QVERIFY(world.click(u"saveOwn"_s));
        QTRY_VERIFY(!world.find(u"saveOwn"_s));
        QTRY_COMPARE(world.accounts.name(), u"Minh Anh"_s);

        QVERIFY(world.click(u"me"_s));
        QVERIFY(world.click(u"editOwn"_s));
        QTRY_VERIFY(world.find(u"ownBirthday"_s));
        QTRY_COMPARE(field(u"ownBirthday"_s), u"03/04/1991"_s);
        QCOMPARE(field(u"ownWords"_s), u"Đi vắng"_s);

        // What was shown before can be shown again, or be deleted.
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"saveOwn"_s));
        for (int n = 1; n <= 3; ++n) {
            QImage square(64, 64, QImage::Format_RGB32);
            square.fill(QColor::fromHsv(n * 90, 160, 200));
            const QString file = world.ownFolder.filePath(u"own-%1.jpg"_s.arg(n));
            QVERIFY(square.save(file));
            world.core->tellFakeServer(u"own picture"_s, u"%1:%2"_s.arg(QString::number(n), file));
        }
        QVERIFY(world.click(u"me"_s));
        QVERIFY(world.click(u"editOwn"_s));
        QTRY_VERIFY(world.find(u"earlier 1"_s) && world.find(u"earlier 2"_s) && !world.find(u"earlier 3"_s));
        QVERIFY(!world.find(u"useEarlier"_s));
        QVERIFY(world.click(u"earlier 1"_s));
        QTest::qWait(150);
        world.picture(u"own-earlier"_s);
        QVERIFY(world.click(u"useEarlier"_s));
        QTRY_VERIFY(world.find(u"earlier 3"_s) && !world.find(u"earlier 1"_s));
        QVERIFY(world.click(u"earlier 2"_s));
        QVERIFY(world.click(u"sure forgetEarlier"_s));
        QVERIFY(world.click(u"yes forgetEarlier"_s));
        QTRY_VERIFY(!world.find(u"earlier 2"_s) && world.find(u"earlier 3"_s));
        // Nothing of that has closed the window.
        QVERIFY(world.find(u"saveOwn"_s));

        // The service may say yes and keep the old words. Then nobody is told that all is well.
        world.core->tellFakeServer(u"drop words"_s);
        world.find(u"ownWords"_s)->setProperty("text", u"Đã về"_s);
        QVERIFY(world.click(u"saveOwn"_s));
        QTRY_COMPARE(world.text(u"ownProblem"_s), words(u"own.wordsDropped"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void stickersAreOfferedForAFewWords()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"input"_s));
        world.insert(u"Xin chào"_s);
        QTRY_VERIFY(world.find(u"hint 0"_s));
        QTest::qWait(150);
        world.picture(u"sticker-hints"_s);
        // Something else is no longer a greeting.
        world.insert(u" bạn"_s);
        QTRY_VERIFY(!world.find(u"hint 0"_s));
        world.find(u"input"_s)->setProperty("text", u"vui"_s);
        QVERIFY(world.click(u"dismissHints"_s));
        QTRY_VERIFY(!world.find(u"hint 0"_s));
        Preferences::instance().setProperty("suggestStickers", false);
        world.find(u"input"_s)->setProperty("text", u"xin chào"_s);
        QTest::qWait(600);
        QVERIFY(!world.find(u"hint 0"_s));
        Preferences::instance().setProperty("suggestStickers", true);
        const int before = world.messages.rowCount();
        QVERIFY(world.click(u"hint 0"_s));
        QTRY_COMPARE(world.messages.rowCount(), before + 1);
        QCOMPARE(world.messages.index(0).data(MessageModel::KindRole).toInt(), int(MessageKind::Sticker));
        QCOMPARE(world.find(u"input"_s)->property("text").toString(), QString());
        QTRY_VERIFY(!world.find(u"hint 0"_s));
    }

    void theFacesAreFetchedAgainWhenTheFirstTimeFailed()
    {
        World world;
        QVERIFY(world.open());
        QImage image(51 * 64, 41 * 64, QImage::Format_RGB32);
        image.fill(Qt::yellow);
        const QString file = world.ownFolder.filePath(u"sheet.png"_s);
        QVERIFY(image.save(file));
        QFile saved(file);
        QVERIFY(saved.open(QFile::ReadOnly));
        const QString sum = QString::fromLatin1(QCryptographicHash::hash(saved.readAll(), QCryptographicHash::Sha256).toHex());
        // Only to learn where the server is.
        world.core->tellFakeServer(u"send film"_s, QStringLiteral(TEST_DATA "/moving.gif"));
        QTRY_COMPARE(world.messages.rowCount(), 2);
        const QUrl address = QUrl(world.messages.index(0).data(MessageModel::UrlRole).toString()).resolved(QUrl(u"later.png"_s));

        QSignalSpy answers(world.core.get(), &CoreClient::commandDone);
        FaceSheet sheet(address.toString(), sum);
        sheet.follow(world.core.get(), &world.accounts);
        const auto hasFailed = [](const QList<QVariant> &answer) { return answer[1].toInt() != 0; };
        QTRY_VERIFY(std::ranges::any_of(answers, hasFailed));
        QVERIFY(!sheet.ready());
        world.core->tellFakeServer(u"offer file"_s, u"later.png:"_s + file);
        world.core->tellFakeServer(u"expire"_s);
        QVERIFY(world.click(u"loginAgain"_s));
        QTRY_VERIFY(world.find(u"code"_s));
        world.core->tellFakeServer(u"renew"_s);
        world.core->tellFakeServer(u"scan"_s);
        QTRY_COMPARE_WITH_TIMEOUT(world.accounts.status(), AccountController::Online, 10'000);
        QTRY_VERIFY(sheet.ready());
    }

    void theFacesOfTheServiceAreOffered()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"chooseEmoji"_s));
        QTRY_VERIFY(world.find(u"emoji 😄"_s));
        QVERIFY2(!world.find(u"emoji :d"_s), "there are no pictures yet");
        QImage image(51 * 64, 41 * 64, QImage::Format_RGB32);
        image.fill(QColor(u"#ffcc33"_s));
        QByteArray png;
        QBuffer buffer(&png);
        QVERIFY(buffer.open(QBuffer::WriteOnly) && image.save(&buffer, "PNG"));
        QVERIFY(FaceSheet::instance().take(png));
        const auto away = qScopeGuard([] {
            FaceSheet::instance().forget();
            Preferences::instance().setProperty("recentFaces", QStringList());
        });
        QTRY_VERIFY(world.find(u"emoji :d"_s));
        QTest::qWait(300);
        world.picture(u"faces"_s);
        QVERIFY(world.click(u"input"_s));
        world.insert(u"vui"_s);
        QVERIFY(world.click(u"chooseEmoji"_s));
        QVERIFY(world.click(u"emoji :d"_s));
        QVERIFY(world.click(u"emoji :b"_s));
        QTRY_COMPARE(world.find(u"input"_s)->property("text").toString(), u"vui :d :b "_s);
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"emoji :d"_s));
        // The latest comes first, and the panel can go straight to a group.
        QCOMPARE(Preferences::instance().property("recentFaces").toStringList(), QStringList({u":b"_s, u":d"_s}));
        QVERIFY(world.click(u"chooseEmoji"_s));
        QTRY_VERIFY(world.find(u"recent :b"_s));
        QTest::qWait(300);
        world.picture(u"faces-lately"_s);
        QVERIFY(world.click(u"jump emoji.food"_s));
        QTRY_VERIFY(world.find(u"emoji 🍎"_s));
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"emoji 🍎"_s));
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QTRY_COMPARE(world.messages.index(0).data(MessageModel::StyledRole).toString().count(u"<img"_s), 2);
        world.core->tellFakeServer(u"react"_s, u"/-heart"_s);
        world.messages.send(u"Chúc mừng 🎉🎂 nhé ❤️ :-bye /-strong"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QTest::qWait(300);
        world.picture(u"faces-sent"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aDoubtfulLinkIsAskedAbout()
    {
        World world;
        QVERIFY(world.open());
        world.messages.send(u"https://zalo.me@example.com/dangnhap"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QMetaObject::invokeMethod(world.find(u"messageList"_s), "linkChosen", Q_ARG(QString, u"https://zalo.me@example.com/dangnhap"_s));
        QTRY_VERIFY(world.find(u"leaveLink"_s) && world.find(u"openAnyway"_s));
        QTest::qWait(250);
        world.picture(u"link-doubt"_s);
        QVERIFY(world.click(u"leaveLink"_s));
        QTRY_VERIFY(!world.find(u"leaveLink"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void anAccountInATextHasACode()
    {
        World world;
        QVERIFY(world.open());
        const auto press = [&](const QString &text) {
            world.messages.send(text);
            const auto newest = [&]() -> QQuickItem * {
                QList<QQuickItem *> items{world.view.contentItem()};
                while (!items.isEmpty()) {
                    QQuickItem *item = items.takeLast();
                    items.append(item->childItems());
                    if (item->isVisible() && item->objectName() == u"words" && item->property("text").toString().contains(u"<a href=\"bank:"_s)
                        && QString(item->property("text").toString()).remove(QRegularExpression(u"<[^>]*>"_s)) == text)
                        return item;
                }
                return nullptr;
            };
            QTRY_VERIFY(newest());
            QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
            QTest::qWait(250);
            QTest::mouseClick(&world.view, Qt::LeftButton, {}, newest()->mapToScene({30, 9}).toPoint());
        };
        press(u"0123456789 vcb nhé"_s);
        QTRY_VERIFY(world.find(u"accountDialog"_s) || world.find(u"closeAccount"_s));
        QCOMPARE(world.text(u"bankNumber"_s), u"0123456789"_s);
        const QVariantMap card = MessageModel::accountCard(u"970436"_s, u"0123456789"_s);
        QCOMPARE(card[u"bank"_s].toString(), u"Vietcombank"_s);
        QVERIFY(card[u"code"_s].toString().startsWith(u"data:image/png;base64,"_s));
        QCOMPARE(MessageModel::accountCard({}, u"0123456789"_s)[u"code"_s].toString(), QString());
        QTest::qWait(250);
        world.picture(u"account"_s);
        QVERIFY(world.click(u"copyNumber"_s));
        QCOMPARE(QGuiApplication::clipboard()->text(), u"0123456789"_s);
        QVERIFY(world.click(u"closeAccount"_s));
        QTRY_VERIFY(!world.find(u"closeAccount"_s));

        // Without a certain bank there is only the number.
        press(u"0987654321 vcb hoặc acb"_s);
        QTRY_COMPARE(QGuiApplication::clipboard()->text(), u"0987654321"_s);
        QVERIFY(!world.find(u"closeAccount"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void preparedTextsAreMadeAndUsed()
    {
        World world;
        QVERIFY(world.open());
        const auto written = [&] { return world.find(u"input"_s)->property("text").toString(); };
        QVERIFY(world.click(u"input"_s));
        world.insert(u"/"_s);
        QVERIFY(world.click(u"editQuick"_s));
        QTRY_VERIFY(world.find(u"quickWord"_s));
        const auto add = [&](const QString &word, const QString &text) {
            world.find(u"quickWord"_s)->setProperty("text", word);
            world.find(u"quickText"_s)->setProperty("text", text);
            return world.click(u"saveQuick"_s);
        };
        QVERIFY(add(u"chào"_s, u"Chào bạn,\nmình đây"_s));
        QTRY_VERIFY(world.find(u"quick entry chào"_s));
        QTRY_COMPARE(world.find(u"quickWord"_s)->property("text").toString(), QString());
        QVERIFY(add(u"camon"_s, u"Cảm ơn bạn nhé"_s));
        QTRY_VERIFY(world.find(u"quick entry camon"_s));
        QTRY_COMPARE(world.find(u"quickWord"_s)->property("text").toString(), QString());
        world.picture(u"quick-dialog"_s);
        QVERIFY(add(u"ba"_s, u"Hết chỗ"_s));
        QTRY_VERIFY(world.text(u"quickProblem"_s).startsWith(u"Không lưu được."_s));
        QVERIFY(world.click(u"quick entry camon"_s));
        QTRY_COMPARE(world.find(u"quickText"_s)->property("text").toString(), u"Cảm ơn bạn nhé"_s);
        QVERIFY(add(u"camon"_s, u"Cảm ơn nhiều"_s));
        QTRY_COMPARE(world.find(u"quickWord"_s)->property("text").toString(), QString());
        QVERIFY(world.click(u"closeQuick"_s));
        QTRY_VERIFY(!world.find(u"quickWord"_s));

        QTRY_VERIFY(world.find(u"quick camon"_s));
        world.picture(u"quick-list"_s);
        world.press(Qt::Key_C);
        world.press(Qt::Key_A);
        QTRY_VERIFY(!world.find(u"quick chào"_s));
        world.press(Qt::Key_Return);
        QTRY_COMPARE(written(), u"Cảm ơn nhiều"_s);
        QVERIFY(!world.find(u"quickMessages"_s));
        QCOMPARE(world.messages.rowCount(), 1);

        world.find(u"input"_s)->setProperty("text", u"/"_s);
        QVERIFY(world.click(u"editQuick"_s));
        QVERIFY(world.click(u"sure remove quick camon"_s));
        QVERIFY(world.click(u"yes remove quick camon"_s));
        QTRY_VERIFY(!world.find(u"quick entry camon"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aFriendIsCalled()
    {
        World world;
        QVERIFY(world.open());
        // The window of a call is another one. Here is what is in it.
        QQuickView window;
        window.engine()->addImageProvider(u"media"_s, new PictureProvider(world.core.get()));
        window.setInitialProperties({{u"call"_s, QVariant::fromValue(&world.call)}});
        window.loadFromModule("App", "CallPanel");
        window.engine()->singletonInstance<QObject *>("App", "Theme")->setProperty("choice", u"dark"_s);
        window.show();
        const auto in = [&](const QString &name) { return window.rootObject()->findChild<QQuickItem *>(name); };
        const auto text = [&](const QString &name) { return in(name)->property("text").toString(); };
        const auto press = [&](const QString &name) {
            const QQuickItem *button = in(name);
            QTest::mouseClick(&window, Qt::LeftButton, {}, button->mapToScene({30, 30}).toPoint());
        };
        const auto picture = [&](const QString &name) {
            if (const QString target = qEnvironmentVariable("SCREENSHOTS"); !target.isEmpty())
                window.grabWindow().save(QDir(target).filePath(name + u".png"_s));
        };

        QVERIFY(world.find(u"startCall"_s)->isEnabled());
        world.picture(u"call-button"_s);
        QVERIFY(world.click(u"startCall"_s));
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        QCOMPARE(text(u"callName"_s), u"Đỗ Ngọc Ánh"_s);
        QCOMPARE(text(u"callStatus"_s), u"Đang đổ chuông…"_s);
        QVERIFY(!world.find(u"startCall"_s)->isEnabled());
        QVERIFY(!in(u"callAccept"_s)->isVisible());
        picture(u"call-ringing"_s);
        world.core->tellFakeServer(u"call act"_s, u"answer:4711:0"_s);
        QTRY_COMPARE(world.call.step(), CallController::Talking);
        QTRY_COMPARE(text(u"callStatus"_s), u"00:01"_s);
        QVERIFY(world.call.level() > 0);
        world.core->tellFakeServer(u"call act"_s, u"mute_audio:4711:1"_s);
        QTRY_VERIFY(world.call.silentThere());
        QCOMPARE(text(u"callSilent"_s), u"Người kia đang tắt micro"_s);
        picture(u"call-talking"_s);
        world.core->tellFakeServer(u"call act"_s, u"mute_audio:4711:0"_s);
        QTRY_VERIFY(!world.call.silentThere());
        press(u"callHold"_s);
        QTRY_VERIFY(world.call.held());
        QTRY_VERIFY(text(u"callStatus"_s).startsWith(u"Đang giữ máy · 00:0"_s));
        picture(u"call-held"_s);
        press(u"callHold"_s);
        QTRY_VERIFY(!world.call.held());
        press(u"callMute"_s);
        QTRY_VERIFY(world.call.muted());
        QTRY_COMPARE(world.call.level(), 0.0);
        press(u"callEnd"_s);
        QTRY_COMPARE(world.call.step(), CallController::HungUp);
        QVERIFY(text(u"callStatus"_s).startsWith(u"Đã kết thúc · 00:0"_s));
        picture(u"call-over"_s);
        QTRY_VERIFY(!world.call.active()); // It goes away by itself.

        world.core->tellFakeServer(u"call"_s, u"1000003"_s);
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        QTRY_COMPARE(text(u"callName"_s), u"Lê Phượng"_s);
        QCOMPARE(text(u"callStatus"_s), u"đang gọi cho bạn"_s);
        picture(u"call-incoming"_s);
        world.call.setDiscreet(true);
        QCOMPARE(text(u"callName"_s), u"Có người"_s);
        world.call.setDiscreet(false);
        press(u"callAccept"_s);
        QTRY_COMPARE(world.call.step(), CallController::Talking);
        world.core->tellFakeServer(u"call act"_s, u"end_call:9:0"_s);
        QTRY_COMPARE(world.call.step(), CallController::HungUp);
        world.messages.setConversationKey(u"g:9000001"_s);
        QTRY_VERIFY(!world.find(u"startCall"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    // A driver that starts anew takes all drawings with it, and Qt only draws lines again that have changed.
    void iconsAreDrawnAgainAfterEverythingWasLost()
    {
        World world;
        QVERIFY(world.open());
        QQmlApplicationEngine engine;
        engine.addImageProvider(u"media"_s, new PictureProvider(world.core.get()));
        engine.setInitialProperties({{u"call"_s, QVariant::fromValue(&world.call)}, {u"room"_s, QRectF(0, 0, 1000, 900)}});
        world.core->tellFakeServer(u"call at"_s, u"1000001:1000002:71"_s);
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        engine.loadFromModule("App", "CallWindow");
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().value(0));
        QVERIFY(window && QTest::qWaitForWindowExposed(window));
        const auto rule = [&] {
            for (const QObject *part : window->findChildren<QObject *>()) {
                if (part->inherits("QQuickShapePath"))
                    return part->property("fillRule").toInt();
            }
            return -1;
        };
        const int before = rule();
        QVERIFY(before >= 0);
        emit window->sceneGraphInvalidated();
        QVERIFY(rule() != before);
    }

    void severalCallAtOnce()
    {
        World world;
        QVERIFY(world.open());
        QQmlApplicationEngine engine;
        engine.addImageProvider(u"media"_s, new PictureProvider(world.core.get()));
        engine.setInitialProperties({{u"call"_s, QVariant::fromValue(&world.call)}, {u"room"_s, QRectF(0, 0, 1000, 900)}});
        world.core->tellFakeServer(u"call at"_s, u"1000001:1000002:71"_s);
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        QVERIFY(world.call.waiting().isEmpty()); // The only one is shown as ever.
        engine.loadFromModule("App", "CallWindow");
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().value(0));
        QVERIFY(window && QTest::qWaitForWindowExposed(window));
        // Those in a list belong to it only for the eye.
        const auto items = [&](const QString &name) {
            QList<QQuickItem *> found, open{window->contentItem()};
            while (!open.isEmpty()) {
                QQuickItem *item = open.takeFirst();
                if (item->objectName().startsWith(name) && item->isVisible())
                    found.append(item);
                open += item->childItems();
            }
            return found;
        };
        const auto press = [&](const QQuickItem *button) {
            QTest::mouseClick(window, Qt::LeftButton, {}, button->mapToScene({15, 15}).toPoint());
        };
        const auto picture = [&](const QString &name) {
            if (const QString target = qEnvironmentVariable("SCREENSHOTS"); !target.isEmpty())
                window->grabWindow().save(QDir(target).filePath(name + u".png"_s));
        };
        world.core->tellFakeServer(u"call at"_s, u"1000001:1000003:72"_s);
        QTRY_COMPARE(world.call.waiting().size(), 2);
        const QVariantMap second = world.call.waiting()[1].toMap();
        QCOMPARE(second[u"name"_s].toString(), u"Lê Phượng"_s);
        QCOMPARE(second[u"info"_s].toString(), u"Gọi thoại tới Minh Hà"_s);
        QTRY_COMPARE(items(u"pick "_s).size(), 2);
        QVERIFY(items(u"callAccept"_s).isEmpty());
        QCOMPARE(window->height(), 380);
        picture(u"call-several"_s);
        press(items(u"pick "_s + second[u"number"_s].toString()).first());
        QTRY_COMPARE(world.call.step(), CallController::Talking);
        QCOMPARE(world.call.name(), u"Lê Phượng"_s);
        // The other one waits below.
        QTRY_COMPARE(items(u"pick "_s).size(), 1);
        QTRY_COMPARE(window->height(), 440);
        const auto edge = [&](const QString &name, qreal part) {
            const QQuickItem *item = items(name).value(0);
            return item ? item->mapToScene({0, item->height() * part}).y() : -1;
        };
        QTRY_VERIFY(edge(u"callStatus"_s, 1) < edge(u"pick "_s, 0));
        QVERIFY(edge(u"pick "_s, 1) < edge(u"callEnd"_s, 0));
        picture(u"call-one-waits"_s);
        window->close();
        // Closing the window ends the call, but whoever waits rings again.
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        QTRY_COMPARE(world.call.name(), u"Đỗ Ngọc Ánh"_s);
        QVERIFY(window->isVisible());
        QVERIFY(items(u"pick "_s).isEmpty());
        window->close();
        QTRY_COMPARE(world.call.step(), CallController::Declined);
        QVERIFY(!window->isVisible());
    }

    void aGroupIsCalled()
    {
        Preferences::instance().setProperty("groupCalls", true);
        const auto reset = qScopeGuard([] { Preferences::instance().setProperty("groupCalls", false); });
        World world;
        QVERIFY(world.open());
        world.core->takeGroupCalls(true);
        world.messages.setConversationKey(u"g:9000001"_s);
        QTRY_VERIFY(world.find(u"startCall"_s));
        QVERIFY(world.find(u"startVideoCall"_s));
        QVERIFY(world.click(u"startCall"_s));
        QTRY_VERIFY(world.find(u"recipient d:1000002"_s));
        QVERIFY(!world.find(u"recipient d:1000003"_s)); // A friend, but not in the group.
        QVERIFY(!world.find(u"recipient d:1000001"_s)); // Nobody calls themselves.
        QVERIFY(world.click(u"recipient d:1000002"_s));
        QVERIFY(world.click(u"recipient d:1000005"_s));
        world.picture(u"call-group-choose"_s);
        QVERIFY(world.click(u"sendToRecipients"_s));
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        QVERIFY(world.call.inGroup());
        QTRY_COMPARE(world.call.name(), u"Nhóm Dự án"_s);
        world.core->tellFakeServer(u"group call act"_s, u"group_answer:22:0:4711"_s);
        QTRY_COMPARE(world.call.step(), CallController::Talking);
        world.call.hangUp();
        QTRY_COMPARE(world.call.step(), CallController::HungUp);
        QCOMPARE(world.warnings, QStringList());
    }

    void aGroupCalls()
    {
        qputenv("SEMLZ_TEST_OPENH264", "1");
        World world;
        qunsetenv("SEMLZ_TEST_OPENH264");
        const QTemporaryDir kept;
        Preferences::instance().setFolder(u"recordings"_s, QUrl::fromLocalFile(kept.path()));
        const auto usual = qScopeGuard([] { Preferences::instance().setFolder(u"recordings"_s, {}); });
        QVERIFY(world.open());
        world.core->takeGroupCalls(true);
        QQuickView window;
        window.engine()->addImageProvider(u"media"_s, new PictureProvider(world.core.get()));
        window.setInitialProperties({{u"call"_s, QVariant::fromValue(&world.call)}});
        window.loadFromModule("App", "CallPanel");
        window.show();
        const auto in = [&](const QString &name) { return window.rootObject()->findChild<QQuickItem *>(name); };
        const auto text = [&](const QString &name) { return in(name)->property("text").toString(); };
        const auto press = [&](const QString &name) {
            QTest::mouseClick(&window, Qt::LeftButton, {}, in(name)->mapToScene({30, 30}).toPoint());
        };
        const auto picture = [&](const QString &name) {
            if (const QString target = qEnvironmentVariable("SCREENSHOTS"); !target.isEmpty())
                window.grabWindow().save(QDir(target).filePath(name + u".png"_s));
        };
        // Also what belongs to a list only for the eye.
        const auto all = [&](const QString &name) -> QQuickItem * {
            QList<QQuickItem *> open{window.rootObject()};
            while (!open.isEmpty()) {
                QQuickItem *item = open.takeFirst();
                if (item->objectName() == name && item->isVisible())
                    return item;
                open += item->childItems();
            }
            return nullptr;
        };
        world.core->tellFakeServer(u"group call"_s, u"1000002"_s);
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        QTRY_COMPARE(text(u"callName"_s), u"Nhóm Dự án"_s);
        QCOMPARE(text(u"callStatus"_s), u"Đỗ Ngọc Ánh đang gọi nhóm"_s);
        picture(u"call-group-incoming"_s);
        world.call.setDiscreet(true);
        QCOMPARE(text(u"callStatus"_s), u"Có người đang gọi nhóm"_s);
        QCOMPARE(text(u"callName"_s), u"Có người"_s);
        world.call.setDiscreet(false);
        press(u"callAccept"_s);
        QTRY_COMPARE(world.call.step(), CallController::Talking);
        QTRY_COMPARE(text(u"callOthers"_s), u"1 người khác: Đỗ Ngọc Ánh"_s);
        world.core->tellFakeServer(u"group call act"_s, u"group_answer:33:0"_s);
        QTRY_COMPARE(text(u"callOthers"_s), u"2 người khác: Đỗ Ngọc Ánh, Trần Quang (tắt micro)"_s);
        QVERIFY(!in(u"callHold"_s)->isVisible()); // Nobody knows how that is told in a group.
        QVERIFY(in(u"callShow"_s)->isVisible());
        picture(u"call-group-talking"_s);
        // Who is there already is not offered again.
        QStringList absent;
        for (const QVariant &one : world.call.absent())
            absent.append(one.toMap()[u"name"_s].toString());
        QCOMPARE(absent, QStringList{u"Lê Phúc"_s});
        press(u"callAdd"_s);
        QTRY_VERIFY(all(u"add 1000006"_s));
        picture(u"call-group-add"_s);
        QTest::mouseClick(&window, Qt::LeftButton, {}, all(u"add 1000006"_s)->mapToScene({30, 20}).toPoint());
        QVERIFY(!all(u"add 1000006"_s));
        // One of them is seen, so all stand side by side.
        QVERIFY(!world.call.seesPartners());
        world.core->tellFakeServer(u"camera on"_s);
        window.resize(560, 420);
        QTRY_VERIFY(all(u"face 22"_s) && all(u"face 22"_s)->width() > 0);
        QCOMPARE(world.call.partners().size(), 2);
        QTest::qWait(300);
        picture(u"call-group-faces"_s);
        // A recording shows what the window does: whoever is seen, and the others with their names.
        world.call.tape(true);
        QTRY_VERIFY(world.call.taping() && world.call.tapeTime() == u"00:02"_s);
        world.call.tape(false);
        QTRY_VERIFY(world.call.tapeName().endsWith(u".mp4"));
        if (const QString target = qEnvironmentVariable("SCREENSHOTS"); !target.isEmpty()) {
            QFile::remove(QDir(target).filePath(u"group.mp4"_s));
            QFile::copy(kept.filePath(world.call.tapeName()), QDir(target).filePath(u"group.mp4"_s));
        }
        world.core->tellFakeServer(u"camera off"_s);
        QTRY_VERIFY(!world.call.seesPartners());
        for (const QString &who : {u"22"_s, u"33"_s})
            world.core->tellFakeServer(u"group call act"_s, u"group_end_call:"_s + who + u":0"_s);
        QTRY_COMPARE(text(u"callOthers"_s), u"Hiện không có ai khác trong cuộc gọi."_s);
        press(u"callEnd"_s);
        QTRY_COMPARE(world.call.step(), CallController::HungUp);
        QCOMPARE(world.warnings, QStringList());
    }

    void whoeverShowsThemselvesIsSeen()
    {
        qputenv("SEMLZ_TEST_OPENH264", "1");
        World world;
        qunsetenv("SEMLZ_TEST_OPENH264");
        Preferences::instance().setProperty("knowsTaping", false);
        QVERIFY(world.open());
        QQmlApplicationEngine engine;
        engine.addImageProvider(u"media"_s, new PictureProvider(world.core.get()));
        // A second display, as it lies beside the first one.
        const QRectF room(1920, 0, 1920, 1040);
        engine.setInitialProperties({{u"call"_s, QVariant::fromValue(&world.call)}, {u"room"_s, room}});
        QStringList warnings;
        connect(&engine, &QQmlEngine::warnings, &engine, [&](const QList<QQmlError> &errors) {
            for (const QQmlError &error : errors)
                warnings.append(error.toString());
        });
        world.core->tellFakeServer(u"video call"_s, u"1000002"_s);
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        engine.loadFromModule("App", "CallWindow");
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst());
        const auto in = [&](const QString &name) { return window->findChild<QQuickItem *>(name); };
        const auto picture = [&](const QString &name) {
            if (const QString target = qEnvironmentVariable("SCREENSHOTS"); !target.isEmpty())
                window->grabWindow().save(QDir(target).filePath(name + u".png"_s));
        };
        QTRY_COMPARE(in(u"callStatus"_s)->property("text").toString(), u"đang gọi video cho bạn"_s);
        QVERIFY(in(u"callUnseen"_s)->isVisible() && !in(u"callPicture"_s)->isVisible());
        QTRY_COMPARE(window->size(), QSize(320, 380));
        const QPoint corner(window->x() + window->width(), window->y() + window->height());
        QCOMPARE(corner, QPoint(3840 - 24, 1040 - 24));
        QVERIFY(room.contains(QRectF(window->geometry())));
        QVERIFY(QTest::qWaitForWindowExposed(window));
        QTRY_COMPARE(in(u"callStatus"_s)->mapToScene({in(u"callStatus"_s)->width() / 2, 0}).x(), 160.0);
        picture(u"call-video-incoming"_s);

        world.call.accept();
        QTRY_COMPARE(world.call.sight(), QSize(320, 240));
        QTRY_COMPARE(window->size(), QSize(560, 420));
        QCOMPARE(QPoint(window->x() + window->width(), window->y() + window->height()), corner);
        QVERIFY(in(u"callPicture"_s)->isVisible() && !in(u"callUnseen"_s)->isVisible());
        // The middle of the test pattern is anything but black.
        const auto shown = [&] {
            const QImage image = window->grabWindow();
            int bright = 0;
            for (int x = 0; x < image.width(); x += 10)
                bright += qGray(image.pixel(x, image.height() / 2)) > 60;
            return bright;
        };
        QTRY_VERIFY(shown() > 20);
        picture(u"call-video"_s);
        const auto press = [&](const QString &name) {
            const QQuickItem *button = in(name);
            QVERIFY2(button && button->isVisible(), qPrintable(name));
            QTest::mouseClick(window, Qt::LeftButton, {}, button->mapToScene({button->width() / 2, button->height() / 2}).toPoint());
        };
        const auto hint = [&] { return in(u"callHint"_s)->property("text").toString(); };
        QCOMPARE(hint(), QString());
        press(u"callShow"_s);
        QTRY_COMPARE_WITH_TIMEOUT(world.call.showing(), CallController::On, 10'000);
        QTRY_COMPARE(world.call.ownSight(), QSize(320, 240));
        QVERIFY(in(u"ownPicture"_s)->isVisible());
        // The first time, one is told what the other side is not.
        press(u"callTape"_s);
        QVERIFY(hint().startsWith(u"Người kia không được báo"));
        QVERIFY(!world.call.taping());
        press(u"callTape"_s);
        QTRY_VERIFY(world.call.taping());
        QTRY_COMPARE(hint(), u"Đang ghi · 00:01"_s);
        picture(u"call-video-both"_s);
        press(u"callTape"_s);
        QTRY_VERIFY(!world.call.taping());
        QTRY_VERIFY(hint().startsWith(u"Đã lưu: Đỗ Ngọc Ánh "));
        const QString kept = world.core->call().tapeFile;
        QCOMPARE(QFileInfo(kept).absolutePath(), QStandardPaths::writableLocation(QStandardPaths::MoviesLocation));
        QVERIFY(kept.endsWith(u".mp4") && QFileInfo(kept).size() > 10'000);
        QFile::remove(kept);
        // A screen takes the place of the camera.
        QVERIFY(!world.call.screens().isEmpty());
        press(u"callScreen"_s);
        QTRY_COMPARE(world.call.ownSight(), QSize(640, 360));
        QVERIFY(world.call.showsScreen());
        picture(u"call-screen"_s);
        press(u"callShow"_s);
        QTRY_COMPARE(world.call.ownSight(), QSize(320, 240));
        QVERIFY(!world.call.showsScreen());
        press(u"callShow"_s);
        QTRY_COMPARE(world.call.showing(), CallController::Off);
        QTRY_VERIFY(!in(u"ownPicture"_s)->isVisible());
        world.call.setDiscreet(true);
        QTRY_VERIFY(!in(u"callPicture"_s)->isVisible());
        world.call.setDiscreet(false);
        QTRY_VERIFY(in(u"callPicture"_s)->isVisible());

        world.core->tellFakeServer(u"camera off"_s);
        QTRY_VERIFY(world.call.sight().isEmpty());
        QTRY_COMPARE(window->size(), QSize(320, 380));
        QCOMPARE(world.call.step(), CallController::Talking);
        world.call.hangUp();
        QTRY_COMPARE(world.call.step(), CallController::HungUp);
        QCOMPARE(warnings, QStringList());
        QCOMPARE(world.warnings, QStringList());
    }

    void theCodecOfCiscoCanBeSwitchedOff()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"page calls"_s));
        QTRY_VERIFY(world.find(u"openH264"_s));
        world.picture(u"settings-calls"_s);
        QVERIFY(world.click(u"openH264"_s));
        QVERIFY(!Preferences::instance().openH264());
        QVERIFY(world.click(u"openH264"_s));
        QVERIFY(Preferences::instance().openH264());
        QVERIFY(world.click(u"codecTerms"_s));
        QTRY_VERIFY(world.text(u"licenceText"_s).contains(u"OpenH264 Video Codec provided by Cisco Systems, Inc."));
        world.picture(u"codec-terms"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void everybodyWhoHelpedIsNamed()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"page credits"_s));
        QTRY_VERIFY(world.find(u"credit Qt"_s));
        const QQuickItem *list = world.find(u"credits"_s);
        QVERIFY(list->property("count").toInt() > 100);
        world.picture(u"settings-credits"_s);
        QVERIFY(world.click(u"credit FFmpeg"_s));
        QTRY_VERIFY(world.text(u"licenceText"_s).contains(u"GNU LESSER GENERAL PUBLIC LICENSE"));
        world.picture(u"licence"_s);
        QVERIFY(world.click(u"closeLicence"_s));
        QTRY_VERIFY(!world.find(u"licenceText"_s));
        // None is without a text.
        const Credits credits;
        for (int row = 0; row < credits.rowCount(); ++row)
            QVERIFY2(credits.text(row).size() > 20, qPrintable(credits.index(row).data(Credits::NameRole).toString()));
        QCOMPARE(world.warnings, QStringList());
    }

    void aCallWithoutAMicrophoneSaysSo()
    {
        qputenv("SEMLZ_TEST_DEAF", "1");
        World world;
        qunsetenv("SEMLZ_TEST_DEAF");
        QVERIFY(world.open());
        QQuickView window;
        window.engine()->addImageProvider(u"media"_s, new PictureProvider(world.core.get()));
        window.setInitialProperties({{u"call"_s, QVariant::fromValue(&world.call)}});
        window.loadFromModule("App", "CallPanel");
        window.show();
        QVERIFY(world.click(u"startCall"_s));
        QTRY_COMPARE(world.call.step(), CallController::Ringing);
        world.core->tellFakeServer(u"call act"_s, u"answer:4711:0"_s);
        QTRY_COMPARE(world.call.step(), CallController::Talking);
        const QQuickItem *button = window.rootObject()->findChild<QQuickItem *>(u"callMute"_s);
        QTRY_VERIFY(button->property("barred").toBool());
        QCOMPARE(button->property("text").toString(), u"Không có micro. Cắm vào là dùng được ngay."_s);
        QTest::mouseClick(&window, Qt::LeftButton, {}, button->mapToScene({30, 30}).toPoint());
        QTest::qWait(150);
        QVERIFY(!world.call.muted());
        if (const QString target = qEnvironmentVariable("SCREENSHOTS"); !target.isEmpty())
            window.grabWindow().save(QDir(target).filePath(u"call-deaf.png"_s));
        world.call.hangUp();
        QTRY_COMPARE(world.call.step(), CallController::HungUp);
        QCOMPARE(world.warnings, QStringList());
    }

    void labelsAreEdited()
    {
        World world;
        QVERIFY(world.open());
        const QQuickItem *list = world.find(u"conversations"_s);
        QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({120, 34}).toPoint());
        QVERIFY(world.click(u"menu label"_s));
        QVERIFY(world.click(u"menu edit labels"_s));
        QTRY_VERIFY(world.find(u"newLabel"_s));
        QVERIFY(world.click(u"newLabel"_s));
        world.insert(u"Khách hàng"_s);
        QVERIFY(world.click(u"addLabel"_s));
        QTRY_COMPARE(world.conversations.labels().size(), 1);
        QVERIFY(world.click(u"label name 1"_s));
        world.find(u"label name 1"_s)->setProperty("text", u"Khách quen"_s);
        world.press(Qt::Key_Return);
        const auto label = [&](const QString &what) { return world.conversations.labels().value(0).toMap()[what].toString(); };
        QTRY_COMPARE(label(u"name"_s), u"Khách quen"_s);
        QCOMPARE(label(u"color"_s), u"#d93a3a"_s);
        world.picture(u"labels"_s);
        // Pressing once does nothing yet, and turning away takes it back.
        QVERIFY(world.click(u"sure remove label 1"_s));
        QVERIFY(world.click(u"newLabel"_s));
        QTRY_VERIFY(world.find(u"sure remove label 1"_s));
        QCOMPARE(world.conversations.labels().size(), 1);
        QVERIFY(world.click(u"sure remove label 1"_s));
        QVERIFY(world.click(u"yes remove label 1"_s));
        QTRY_COMPARE(world.conversations.labels().size(), 0);
        QVERIFY(world.click(u"closeLabels"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void anActionTheServerRefusesIsExplained()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"refuse"_s, u"1"_s);
        world.messages.react(world.messages.index(0).data(MessageModel::LocalIdRole).toLongLong(), u"/-heart"_s);
        QTRY_COMPARE(world.text(u"toast"_s), u"Không thả được cảm xúc. Hãy thử lại."_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void anAnswerIsForgottenWhenAnotherConversationIsOpened()
    {
        World world;
        QVERIFY(world.open());
        world.find(u"composer"_s)->setProperty("answering", world.messages.quoted(world.messages.index(0).data(MessageModel::LocalIdRole).toLongLong()));
        QTRY_VERIFY(world.find(u"answering"_s));
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_VERIFY(!world.find(u"answering"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void picturesAreShownOpenedAndSaved()
    {
        World world;
        QVERIFY(world.open());
        // Three landscapes, the first one tall, and one address that leads nowhere.
        const QStringList names{u"cao.png"_s, u"hai.png"_s, u"ba.png"_s};
        for (int n = 0; n < names.size(); ++n) {
            QImage image(n == 0 ? QSize(600, 900) : QSize(1200, 800), QImage::Format_RGB32);
            image.fill(QColor::fromHsv(n * 90 + 20, 140, 220));
            QPainter painter(&image);
            painter.setBrush(QColor::fromHsv(n * 90 + 40, 90, 120));
            painter.drawEllipse(image.rect().adjusted(100, 300, -100, 300));
            painter.end();
            const QString path = world.ownFolder.filePath(names[n]);
            QVERIFY(image.save(path));
            world.core->tellFakeServer(u"offer file"_s, names[n] + u':' + path);
        }
        world.core->tellFakeServer(u"send pictures"_s, u"cao.png@600x900"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        const auto shown = [&] {
            QSet<QString> ready; // Rows that the list keeps for later show the same again.
            QList<QQuickItem *> items{world.find(u"messageList"_s)};
            while (!items.isEmpty()) {
                const QQuickItem *item = items.takeLast();
                if (item->inherits("QQuickImage") && item->property("status").toInt() == 1 && item->isVisible())
                    ready.insert(item->property("source").toString());
                items.append(item->childItems());
            }
            return int(ready.size());
        };
        QTRY_COMPARE(shown(), 1);
        world.picture(u"picture"_s);

        // Of a different album: the first picture is not part of it.
        world.core->tellFakeServer(u"write"_s, u"Thêm nữa này"_s);
        world.core->tellFakeServer(u"send pictures"_s, u"hai.png@1200x800,ba.png@1200x800,thieu.png"_s);
        QTRY_COMPARE(world.messages.rowCount(), 4);
        QTRY_COMPARE(world.messages.index(0).data(MessageModel::PicturesRole).toList().size(), 3); // One after the other.
        QTRY_COMPARE(shown(), 3);
        QTest::qWait(200);
        world.picture(u"album"_s);

        // The viewer goes through all of them, in the order in which they came.
        const QVariantList all = world.messages.allPictures();
        QCOMPARE(all.size(), 4);
        const QQuickItem *list = world.find(u"messageList"_s);
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, list->mapToScene({130, list->height() - 60}).toPoint());
        QTRY_VERIFY(world.find(u"viewer"_s) || world.find(u"viewed"_s));
        QTRY_COMPARE(world.find(u"viewed"_s)->property("status").toInt(), 1);
        QCOMPARE(world.find(u"viewed"_s)->property("source").toString(), all[1].toMap()[u"source"_s].toString());
        QTest::qWait(100);
        world.picture(u"viewer"_s);
        world.press(Qt::Key_Left);
        QTRY_COMPARE(world.find(u"viewed"_s)->property("source").toString(), all[0].toMap()[u"source"_s].toString());
        QVERIFY(!world.find(u"previousPicture"_s));

        QGuiApplication::clipboard()->clear();
        QVERIFY(world.click(u"copyPicture"_s));
        QTRY_COMPARE(QGuiApplication::clipboard()->image().size(), QSize(600, 900));
        QGuiApplication::clipboard()->clear();
        world.messages.copyPicture(all[0].toMap()[u"localId"_s].toLongLong());
        QTRY_COMPARE(QGuiApplication::clipboard()->image().size(), QSize(600, 900));

        // Turned, it still fits, and is copied as it is seen.
        const auto seen = [&] {
            const QQuickItem *viewed = world.find(u"viewed"_s);
            return viewed->mapRectToScene({0, 0, viewed->width(), viewed->height()}).toRect();
        };
        QTRY_VERIFY(seen().height() > seen().width());
        const int tall = seen().height();
        QVERIFY(world.click(u"turnRight"_s));
        QTRY_VERIFY(seen().width() > seen().height());
        QVERIFY(seen().height() < seen().top() + seen().height() && seen().bottom() < world.find(u"pictureTools"_s)->mapToScene({0, 0}).y());
        QTest::qWait(100);
        world.picture(u"viewer-turned"_s);
        const QPoint middle = seen().center();
        QTest::mouseClick(&world.view, Qt::RightButton, {}, middle);
        QTRY_VERIFY(world.find(u"menu copyPicture"_s));
        QVERIFY(!world.find(u"menu copyWords"_s));
        QVERIFY(!world.find(u"menu forward"_s)); // Of the message that lies under it.
        QTest::qWait(100);
        world.picture(u"viewer-menu"_s);
        QGuiApplication::clipboard()->clear();
        QVERIFY(world.click(u"menu copyPicture"_s));
        QTRY_COMPARE(QGuiApplication::clipboard()->image().size(), QSize(900, 600));
        QVERIFY(world.click(u"turnLeft"_s));
        QTRY_COMPARE(seen().height(), tall);
        // It cannot get smaller than the window shows it, and not larger without end.
        QVERIFY(!world.find(u"zoomOut"_s)->isEnabled());
        for (int n = 0; n < 6; ++n)
            world.click(u"zoomIn"_s);
        QVERIFY(!world.find(u"zoomIn"_s)->isEnabled());
        QVERIFY(seen().height() > 2 * tall);
        while (world.find(u"zoomOut"_s)->isEnabled())
            QVERIFY(world.click(u"zoomOut"_s));
        QTRY_COMPARE(seen().height(), tall);

        QStandardPaths::setTestModeEnabled(true);
        QSignalSpy saved(&world.messages, &MessageModel::fileSaved);
        QVERIFY(world.click(u"savePicture"_s));
        QTRY_COMPARE(saved.size(), 1);
        const QString path = saved[0][0].toString();
        QVERIFY2(QFileInfo(path).fileName().startsWith(u"Zalo ") && path.endsWith(u".png"), qPrintable(path));
        QCOMPARE(QImage(path).size(), QSize(600, 900));
        QVERIFY(QFile::remove(path));
        // Somewhere else, as long as that is there.
        Preferences &choices = Preferences::instance();
        const QTemporaryDir other;
        choices.setFolder(u"downloads"_s, QUrl::fromLocalFile(other.path()));
        QVERIFY(world.click(u"savePicture"_s));
        QTRY_COMPARE(saved.size(), 2);
        QCOMPARE(QFileInfo(saved[1][0].toString()).absolutePath(), QFileInfo(other.path()).absoluteFilePath());
        QTRY_VERIFY(world.text(u"toast"_s).endsWith(QFileInfo(other.path()).fileName()));
        choices.setProperty("downloads", u"/nowhere/at/all"_s);
        QCOMPARE(choices.folder("downloads"), QStandardPaths::writableLocation(QStandardPaths::DownloadLocation));
        QCOMPARE(choices.folder("recordings"), QStandardPaths::writableLocation(QStandardPaths::MoviesLocation));
        choices.setProperty("downloads", QString());
        QStandardPaths::setTestModeEnabled(false);
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"viewed"_s));
        // The one that leads nowhere.
        QCOMPARE(world.warnings.size(), 1);
        QVERIFY(world.warnings[0].contains(u"no picture"));
    }

    void textInAPictureCanBeMarkedAndCopied()
    {
        World world;
        QVERIFY(world.open());
        const QString path = QFINDTESTDATA("../../crates/im-ocr/tests/chat.png");
        QVERIFY(!path.isEmpty());
        world.core->tellFakeServer(u"offer file"_s, u"chat.png:"_s + path);
        world.core->tellFakeServer(u"send pictures"_s, u"chat.png@340x170"_s);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTest::qWait(300); // It is laid out.
        const QQuickItem *list = world.find(u"messageList"_s);
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, list->mapToScene({130, list->height() - 60}).toPoint());
        QTRY_VERIFY(world.find(u"viewed"_s));
        // Nothing is read before somebody asks for it.
        QTRY_VERIFY(world.find(u"readPicture"_s));
        QTest::qWait(400);
        QVERIFY(world.find(u"letters"_s) && !world.find(u"letters"_s)->property("enabled").toBool());
        QVERIFY(!world.find(u"reading"_s));
        world.picture(u"picture-read"_s);
        QVERIFY(world.click(u"readPicture"_s));
        QTRY_VERIFY(world.find(u"letters"_s)->property("enabled").toBool());
        QCOMPARE(world.text(u"reading"_s), u"Kéo chuột trên chữ để chọn"_s);
        const QQuickItem *letters = world.find(u"letters"_s);
        // In points of the picture, as it was made.
        const auto at = [&](qreal x, qreal y) { return letters->mapToScene({x / 340 * letters->width(), y / 170 * letters->height()}).toPoint(); };
        const auto copied = [&] {
            QGuiApplication::clipboard()->clear();
            QTest::keyClick(&world.view, Qt::Key_C, Qt::ControlModifier);
            return QGuiApplication::clipboard()->text();
        };
        QTest::mouseMove(&world.view, at(60, 33));
        QTRY_COMPARE(letters->cursor().shape(), Qt::IBeamCursor);
        QTest::mousePress(&world.view, Qt::LeftButton, {}, at(60, 33));
        QTest::mouseMove(&world.view, at(100, 60));
        QTest::mouseMove(&world.view, at(60, 83));
        QTest::mouseRelease(&world.view, Qt::LeftButton, {}, at(60, 83));
        QTRY_VERIFY(world.find(u"pickedWords"_s));
        world.picture(u"picture-text"_s);
        QCOMPARE(copied(), u"Chiều nay họp lúc 9 giờ nhé\nMã cửa"_s);

        QTest::mouseDClick(&world.view, Qt::LeftButton, {}, at(120, 133));
        QCOMPARE(copied(), u"bring"_s);
        QTest::keyClick(&world.view, Qt::Key_A, Qt::ControlModifier);
        QCOMPARE(copied().count(u'\n'), 2);
        QTest::mouseClick(&world.view, Qt::RightButton, {}, at(120, 133));
        QTRY_VERIFY(world.find(u"menu copyWords"_s));
        world.picture(u"picture-text-menu"_s);
        QGuiApplication::clipboard()->clear();
        QVERIFY(world.click(u"menu copyWords"_s));
        QVERIFY(QGuiApplication::clipboard()->text().endsWith(u"printed report"));
        // Beside the words a click takes the marks away, and only the next one goes to the picture.
        QTRY_VERIFY(!world.find(u"menu copyWords"_s));
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, at(330, 5));
        QTRY_VERIFY(!world.find(u"pickedWords"_s));
        QVERIFY(world.find(u"viewer"_s) || world.find(u"viewed"_s));

        // Whoever chooses so has every picture read as soon as it is opened.
        QVERIFY(!Preferences::instance().property("readPictures").toBool());
        QVERIFY(world.click(u"option true"_s));
        QTRY_VERIFY(Preferences::instance().property("readPictures").toBool());
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"viewed"_s));
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, list->mapToScene({130, list->height() - 60}).toPoint());
        QTRY_VERIFY(world.find(u"letters"_s) && world.find(u"letters"_s)->property("enabled").toBool());
        world.picture(u"picture-automatic"_s);
        Preferences::instance().setProperty("readPictures", false);
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"viewed"_s));

        // The same from what the conversation shares.
        QVERIFY(world.click(u"showDetails"_s));
        const QString shared = u"sharedPicture "_s + QString::number(world.messages.index(0).data(MessageModel::LocalIdRole).toLongLong());
        QTRY_VERIFY(world.find(shared));
        QVERIFY(world.click(shared));
        QTRY_VERIFY(world.find(u"readPicture"_s));
        QVERIFY(world.click(u"readPicture"_s));
        QTRY_VERIFY(world.find(u"letters"_s) && world.find(u"letters"_s)->property("enabled").toBool());
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"viewed"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void picturesAndFilesAreOfferedThenSent()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.find(u"choosePictures"_s) && world.find(u"chooseFiles"_s));
        const QStringList names{u"biển.png"_s, u"núi.png"_s, u"Danh sách khách.xlsx"_s};
        QList<QUrl> urls;
        for (const QString &name : names) {
            const QString path = world.ownFolder.filePath(name);
            if (name.endsWith(u"png")) {
                QImage image(900, 600, QImage::Format_RGB32);
                image.fill(QColor::fromHsv(int(urls.size()) * 60 + 190, 140, 220));
                QVERIFY(image.save(path));
            } else {
                QFile file(path);
                QVERIFY(file.open(QFile::WriteOnly) && file.write(QByteArray(48 * 1024, 'x')) > 0);
            }
            urls.append(QUrl::fromLocalFile(path));
        }
        // One after the other, as somebody does who takes several shots of the screen.
        for (int n = 0; n < 2; ++n) {
            QImage shot(40 + n, 30, QImage::Format_RGB32);
            shot.fill(Qt::darkYellow);
            QGuiApplication::clipboard()->setImage(shot);
            world.press(Qt::Key_V, Qt::ControlModifier);
            QTRY_COMPARE(world.text(u"attachedCount"_s), u"%1 ảnh"_s.arg(n + 1));
        }
        QVERIFY(world.click(u"removeAll"_s));
        QTRY_VERIFY(!world.find(u"attachedCount"_s));
        QTRY_COMPARE(world.view.focusObject(), world.find(u"input"_s));

        // As browsers copy a picture: with its address, which nobody wants to send.
        QImage fromPage(40, 30, QImage::Format_RGB32);
        fromPage.fill(Qt::darkCyan);
        const auto paste = [&](const QString &text, const QString &html) {
            auto *copied = new QMimeData;
            copied->setImageData(fromPage);
            copied->setText(text);
            copied->setHtml(html);
            QGuiApplication::clipboard()->setMimeData(copied);
            return MessageModel::copiedFiles().size();
        };
        const QString address = u"https://example.com/v/a_n.jpg?stp=dst-jpg&oe=6B39"_s;
        QCOMPARE(paste(address, u"<img src=\"%1\">"_s.arg(address)), 1);
        QCOMPARE(paste(address, {}), 1);
        QCOMPARE(paste({}, {}), 1);
        // A table, of which some programs add a picture.
        QCOMPARE(paste(u"Tên\tĐiểm"_s, u"<table><tr><td>Tên</td></tr></table>"_s), 0);
        QCOMPARE(paste(address, u"<table><tr><td>%1</td></tr></table>"_s.arg(address)), 0);
        auto *page = new QMimeData;
        page->setImageData(fromPage);
        page->setUrls({QUrl(address)});
        QGuiApplication::clipboard()->setMimeData(page);
        QCOMPARE(MessageModel::copiedFiles().size(), 1);

        auto *copied = new QMimeData;
        copied->setUrls(urls + QList<QUrl>{QUrl(u"https://example.com/x.png"_s)});
        QGuiApplication::clipboard()->setMimeData(copied);
        world.press(Qt::Key_V, Qt::ControlModifier);
        QTRY_COMPARE(world.text(u"attachedCount"_s), u"2 ảnh và 1 tệp"_s);
        // The words are written where all others are, and nothing covers the messages.
        QTRY_COMPARE(world.view.focusObject(), world.find(u"input"_s));
        QVERIFY(world.find(u"send"_s)->isEnabled());
        QVERIFY(world.find(u"attached"_s)->mapToScene({0, 0}).y() > world.find(u"input"_s)->mapToScene({0, 0}).y());
        // The same ones again are still the same ones.
        world.press(Qt::Key_V, Qt::ControlModifier);
        QTest::qWait(300);
        QCOMPARE(world.text(u"attachedCount"_s), u"2 ảnh và 1 tệp"_s);
        world.picture(u"attached"_s);
        // One picture is taken out.
        QVERIFY(world.click(u"removePicture"_s));
        QTRY_COMPARE(world.text(u"attachedCount"_s), u"1 ảnh và 1 tệp"_s);

        // They stay with their conversation.
        const QString key = world.messages.conversationKey();
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_VERIFY(!world.find(u"attachedCount"_s));
        world.messages.setConversationKey(key);
        QTRY_COMPARE(world.text(u"attachedCount"_s), u"1 ảnh và 1 tệp"_s);

        world.core->tellFakeServer(u"hold files"_s, u"yes"_s);
        QTRY_COMPARE(world.view.focusObject(), world.find(u"input"_s));
        world.insert(u"Gửi bạn nhé"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.messages.rowCount(), 4);
        QTRY_VERIFY(!world.find(u"attachedCount"_s));
        QCOMPARE(world.text(u"input"_s), QString());
        const auto row = [&](MessageModel::Kind kind) {
            for (int n = 0; n < world.messages.rowCount(); ++n) {
                if (world.messages.index(n).data(MessageModel::KindRole).toInt() == kind)
                    return world.messages.index(n);
            }
            return QModelIndex();
        };
        QTRY_COMPARE(row(MessageModel::Photo).data(MessageModel::StateRole).toInt(), int(MessageRow::Sent));
        QTRY_COMPARE(row(MessageModel::File).data(MessageModel::ProgressRole).toDouble(), 1.0);
        QTRY_VERIFY(world.find(u"stopSending"_s));
        QTest::qWait(200);
        world.picture(u"sending"_s);
        QVERIFY(world.click(u"stopSending"_s));
        QTRY_COMPARE(row(MessageModel::File).data(MessageModel::StateRole).toInt(), int(MessageRow::Failed));

        world.core->tellFakeServer(u"hold files"_s, u"no"_s);
        QVERIFY(world.click(u"repair"_s));
        for (int n = 0; n < 3; ++n)
            QTRY_COMPARE(world.messages.index(n).data(MessageModel::StateRole).toInt(), int(MessageRow::Sent));
        QCOMPARE(world.warnings, QStringList());
    }

    void anAnswerWithAPictureStaysAnAnswer()
    {
        World world;
        QVERIFY(world.open());
        const QString path = world.ownFolder.filePath(u"núi.png"_s);
        QImage image(90, 60, QImage::Format_RGB32);
        image.fill(Qt::darkGreen);
        QVERIFY(image.save(path));
        const auto attach = [&] {
            QMetaObject::invokeMethod(world.find(u"composer"_s), "attach",
                                      Q_ARG(QVariant, world.messages.describeFiles({QUrl::fromLocalFile(path)})));
            return QTest::qWaitFor([&] { return world.find(u"attachedCount"_s); });
        };
        const int before = world.messages.rowCount();
        QVERIFY(attach());
        QVERIFY(world.click(u"removeAll"_s));
        QTRY_VERIFY(!world.find(u"attachedCount"_s) && !world.find(u"send"_s)->isEnabled());

        // A picture needs no words.
        QVERIFY(attach());
        QVERIFY(world.click(u"send"_s));
        QTRY_COMPARE(world.messages.rowCount(), before + 1);

        const auto old = world.messages.index(before).data(MessageModel::LocalIdRole);
        world.find(u"composer"_s)->setProperty("answering", world.messages.quoted(old.toLongLong()));
        QVERIFY(attach());
        world.insert(u"Đây nhé"_s);
        QVERIFY(world.click(u"send"_s));
        QTRY_COMPARE(world.messages.rowCount(), before + 3);
        int answers = 0;
        for (int n = 0; n < 2; ++n) {
            const QModelIndex row = world.messages.index(n);
            const bool isAnswer = row.data(MessageModel::BodyRole).toString() == u"Đây nhé";
            QCOMPARE(row.data(MessageModel::QuoteTextRole).toString().isEmpty(), !isAnswer);
            answers += isAnswer;
        }
        QCOMPARE(answers, 1);
        QVERIFY(!world.find(u"attachedCount"_s) && !world.find(u"answering"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aCopiedPictureBecomesAFileAndTextStaysText()
    {
        QStandardPaths::setTestModeEnabled(true);
        QImage image(20, 10, QImage::Format_RGB32);
        image.fill(Qt::red);
        QGuiApplication::clipboard()->setImage(image);
        const QList<QUrl> files = MessageModel::copiedFiles();
        QCOMPARE(files.size(), 1);
        QCOMPARE(QImage(files[0].toLocalFile()).size(), QSize(20, 10));
        QVERIFY(QFile::remove(files[0].toLocalFile()));
        QStandardPaths::setTestModeEnabled(false);
        QGuiApplication::clipboard()->setText(u"chữ"_s);
        QVERIFY(MessageModel::copiedFiles().isEmpty());

        World world;
        QVERIFY(world.open());
        world.press(Qt::Key_V, Qt::ControlModifier);
        QTRY_COMPARE(world.find(u"input"_s)->property("text").toString(), u"chữ"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void stickersAndEmojiAreChosenAndSent()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"chooseEmoji"_s));
        QVERIFY(world.click(u"emoji 😄"_s));
        QVERIFY(world.click(u"emoji 😆"_s));
        QTRY_COMPARE(world.find(u"input"_s)->property("text").toString(), u"😄😆"_s);
        QTest::qWait(100);
        world.picture(u"emoji"_s);
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"emoji"_s));
        QTRY_COMPARE(world.view.focusObject(), world.find(u"input"_s));

        QVERIFY(world.click(u"chooseSticker"_s));
        QVERIFY(world.click(u"pack-12"_s));
        QTRY_VERIFY(world.find(u"sticker"_s));
        QTest::qWait(100);
        world.picture(u"stickers"_s);
        QVERIFY(world.click(u"sticker"_s));
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QCOMPARE(world.messages.index(0).data(MessageModel::KindRole).toInt(), int(MessageModel::Sticker));
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QTRY_VERIFY(!world.find(u"packs"_s));

        // Now it is among the recent ones, and others are found by a word.
        QVERIFY(world.click(u"chooseSticker"_s));
        QTRY_COMPARE(world.find(u"stickers"_s)->property("count").toInt(), 1);
        world.find(u"stickerSearch"_s)->forceActiveFocus();
        world.type(u"vui"_s);
        QTRY_VERIFY(world.core && world.find(u"stickers"_s)->property("count").toInt() == 1);
        // The pictures are not on this machine's server.
        for (const QString &warning : std::as_const(world.warnings))
            QVERIFY2(warning.contains(u"no picture"), qPrintable(warning));
    }

    void someoneIsFoundByTheirNumberAndAsked()
    {
        World world;
        world.core->tellFakeServer(u"stranger"_s, u"1000009:0900000009:Bùi Gia Hân"_s);
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-people"_s));
        QVERIFY(world.click(u"contactSearch"_s));
        world.type(u"0900000008"_s);
        QTRY_VERIFY(world.find(u"findByPhone"_s));
        QVERIFY2(!world.find(u"personCard"_s) && !world.find(u"personName"_s), "nothing is asked while it is being typed");
        world.press(Qt::Key_Return);
        QTRY_VERIFY(world.find(u"toast"_s));
        QTRY_VERIFY(!world.find(u"personName"_s));

        QVERIFY(world.click(u"contactSearch"_s));
        world.press(Qt::Key_Backspace);
        world.type(u"9"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.text(u"personName"_s), u"Bùi Gia Hân"_s);
        QVERIFY(!world.find(u"personRemove"_s));
        world.picture(u"person-stranger"_s);
        QVERIFY(world.click(u"personAsk"_s));
        QTRY_VERIFY(world.find(u"personWords"_s));
        QVERIFY(!world.text(u"personWords"_s).isEmpty());
        world.type(u"Chao Han"_s);
        world.picture(u"person-ask"_s);
        world.press(Qt::Key_Return);
        QTRY_VERIFY(world.find(u"personTakeBack"_s));
        QVERIFY(!world.find(u"personAsk"_s));

        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"personName"_s));
        QVERIFY(world.click(u"people requests"_s));
        world.picture(u"requests-sent"_s);
        QVERIFY(world.click(u"takeBack 1000009"_s));
        QTRY_VERIFY(!world.find(u"takeBack 1000009"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aRequestIsSeenAndAccepted()
    {
        World world;
        world.core->tellFakeServer(u"stranger"_s, u"1000009:0900000009:Bùi Gia Hân"_s);
        QVERIFY(world.open());
        QTRY_COMPARE(world.contacts.rowCount(), 5);
        world.core->tellFakeServer(u"ask to be friends"_s, u"1000009:Mình là Hân, lớp cũ của bạn đây"_s);
        QVERIFY(world.click(u"section-people"_s));
        QVERIFY(world.click(u"people requests"_s));
        QTRY_VERIFY(world.find(u"accept 1000009"_s));
        world.picture(u"requests"_s);
        QVERIFY(world.click(u"accept 1000009"_s));
        QTRY_VERIFY(!world.find(u"accept 1000009"_s));
        QVERIFY(world.click(u"people friends"_s));
        QTRY_COMPARE(world.contacts.rowCount(), 5); // Without the group, but with the new friend.
        QCOMPARE(world.warnings, QStringList());
    }

    void aSuggestedPersonIsNotSuggestedAgain()
    {
        World world;
        world.core->tellFakeServer(u"stranger"_s, u"1000009:0900000009:Bùi Gia Hân"_s);
        world.core->tellFakeServer(u"suggest"_s, u"1000009"_s);
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-people"_s));
        QVERIFY(world.click(u"people requests"_s));
        QTRY_VERIFY(world.find(u"dismiss 1000009"_s));
        QVERIFY(!world.find(u"accept 1000009"_s) && !world.find(u"takeBack 1000009"_s));
        QTest::qWait(200);
        world.picture(u"suggested"_s);
        QVERIFY(world.click(u"dismiss 1000009"_s));
        QTRY_VERIFY(!world.find(u"dismiss 1000009"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aFriendIsRenamedBlockedAndRemoved()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"headerFace"_s));
        QTRY_COMPARE(world.text(u"personName"_s), u"Đỗ Ngọc Ánh"_s);
        QVERIFY(!world.find(u"personAsk"_s));
        world.picture(u"person-friend"_s);
        QVERIFY(world.click(u"commonGroups"_s));
        QTRY_VERIFY(world.find(u"common g:9000001"_s));
        QVERIFY(world.click(u"personShare"_s));
        QVERIFY(world.click(u"recipient d:1000003"_s));
        QVERIFY(world.click(u"sendToRecipients"_s));
        QTRY_COMPARE(world.conversations.index(0).data(ConversationModel::KeyRole), u"d:1000003"_s);
        QVERIFY(world.click(u"personRename"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"personWords"_s));
        world.type(u"Co Anh"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.text(u"personName"_s), u"Co Anh"_s);
        QTRY_COMPARE(world.conversations.titleOf(u"d:1000002"_s), u"Co Anh"_s);

        const QString block = world.text(u"personBlock"_s);
        QVERIFY(world.click(u"personBlock"_s));
        QTRY_VERIFY(world.text(u"personBlock"_s) != block && world.find(u"personBlock"_s)->isEnabled());
        QVERIFY(world.click(u"personBlock"_s));
        QTRY_COMPARE(world.text(u"personBlock"_s), block);

        QVERIFY(world.click(u"personRemove"_s));
        QVERIFY2(world.find(u"personRename"_s), "one press removes nobody");
        QVERIFY(world.click(u"personRemove"_s));
        QTRY_VERIFY(world.find(u"personAsk"_s));
        QVERIFY(world.click(u"personWrite"_s));
        QTRY_VERIFY(!world.find(u"personName"_s));
        QCOMPARE(world.messages.conversationKey(), u"d:1000002"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void somebodyWhoIsNoFriendHasANameInTheConversation()
    {
        World world;
        world.core->tellFakeServer(u"stranger"_s, u"1000009:0900000009:Bùi Gia Hân"_s);
        QVERIFY(world.open());
        QMetaObject::invokeMethod(world.view.rootObject()->findChild<People *>(), "show", Q_ARG(QString, u"1000009"_s));
        QVERIFY(world.click(u"personWrite"_s));
        QTRY_COMPARE(world.messages.conversationKey(), u"d:1000009"_s);
        QTRY_COMPARE(world.text(u"title"_s), u"Bùi Gia Hân"_s);
        // We write first, so that no message tells their name.
        world.messages.send(u"Chào bạn"_s);
        QTRY_COMPARE(world.conversations.titleOf(u"d:1000009"_s), u"Bùi Gia Hân"_s);
        world.picture(u"stranger-named"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void anOfficialAccountIsNoPerson()
    {
        World world;
        world.core->tellFakeServer(u"stranger"_s, u"1000077:0900000077:Báo Mới OA"_s);
        QVERIFY(world.open());
        QMetaObject::invokeMethod(world.view.rootObject()->findChild<People *>(), "show", Q_ARG(QString, u"1000077"_s));
        QTRY_COMPARE(world.text(u"personName"_s), u"Báo Mới OA"_s);
        QTRY_VERIFY(world.find(u"personWrite"_s));
        QTest::qWait(200);
        world.picture(u"official"_s);
        QVERIFY(!world.find(u"personAsk"_s) && !world.find(u"personShare"_s));
        // Blocked in its own way, and its conversation says so.
        QVERIFY(world.click(u"personBlock"_s));
        QTRY_VERIFY(world.find(u"personBlock"_s) && world.text(u"personBlock"_s) == u"Bỏ chặn"_s);
        QVERIFY(world.click(u"personWrite"_s));
        QTRY_VERIFY(world.find(u"blockedBar"_s));
        QVERIFY(world.click(u"unblockHere"_s));
        QTRY_VERIFY(!world.find(u"blockedBar"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void invitationsIntoGroupsAreAnswered()
    {
        World world;
        world.core->tellFakeServer(u"invite"_s, u"9000011:Đi bơi"_s);
        world.core->tellFakeServer(u"invite"_s, u"9100012:Đọc sách"_s);
        world.core->tellFakeServer(u"invite"_s, u"9000013:Bán hàng"_s);
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-people"_s));
        QVERIFY(world.click(u"people requests"_s));
        QTRY_VERIFY(world.find(u"joinGroup 9000011"_s));
        world.picture(u"invitations"_s);
        QVERIFY(world.click(u"joinGroup 9000011"_s));
        QTRY_VERIFY(!world.find(u"invitation 9000011"_s));
        QTRY_COMPARE(world.contacts.nameOf(u"g:9000011"_s), u"Đi bơi"_s);
        QVERIFY(world.click(u"joinGroup 9100012"_s));
        QTRY_VERIFY(world.find(u"invitation 9100012"_s) && !world.find(u"joinGroup 9100012"_s));
        QVERIFY(world.click(u"declineGroup 9000013"_s));
        QTRY_VERIFY(!world.find(u"invitation 9000013"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aGroupIsArranged()
    {
        World world;
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        QVERIFY(world.click(u"showDetails"_s));
        QTRY_COMPARE(world.text(u"groupName"_s), u"Nhóm Dự án"_s);
        world.core->tellFakeServer(u"knock"_s, u"1000009:Bùi Gia Hân"_s);
        QTRY_VERIFY(world.find(u"letIn 1000009"_s));
        world.picture(u"group"_s);
        QVERIFY(world.click(u"letIn 1000009"_s));
        QTRY_VERIFY(!world.find(u"letIn 1000009"_s));

        QVERIFY(world.click(u"renameGroup"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"groupNewName"_s));
        world.type(u"Du an moi"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.text(u"groupName"_s), u"Du an moi"_s);
        QTRY_COMPARE(world.contacts.nameOf(u"g:9000001"_s), u"Du an moi"_s);

        QVERIFY(world.click(u"openLink"_s));
        QTRY_VERIFY(world.text(u"groupLink"_s).startsWith(u"https://zalo.me/g/"));
        QVERIFY(world.click(u"copyLink"_s));
        QCOMPARE(QGuiApplication::clipboard()->text(), world.text(u"groupLink"_s));

        QVERIFY(world.click(u"showMembers"_s));
        QTRY_VERIFY(world.find(u"member 1000009"_s));
        QVERIFY(world.click(u"member 1000005"_s));
        QTRY_VERIFY(world.find(u"menu promote"_s));
        world.picture(u"group-member"_s);
        QVERIFY(world.click(u"menu remove"_s));
        QVERIFY2(world.find(u"member 1000005"_s), "only asked so far");
        QVERIFY(world.click(u"confirmGroup"_s));
        QTRY_VERIFY(!world.find(u"member 1000005"_s));
        QVERIFY(world.click(u"member 1000009"_s));
        QVERIFY(world.click(u"menu block"_s));
        QVERIFY(world.click(u"confirmGroup"_s));
        QTRY_VERIFY(!world.find(u"member 1000009"_s));
        QTRY_VERIFY(world.find(u"unblock 1000009"_s));
        world.picture(u"group-blocked"_s);
        QVERIFY(world.click(u"unblock 1000009"_s));
        QTRY_VERIFY(!world.find(u"unblock 1000009"_s));

        QVERIFY(world.click(u"addMembers"_s));
        QTRY_VERIFY(world.find(u"recipient d:1000003"_s));
        QVERIFY2(!world.find(u"recipient d:1000002"_s), "is in the group already");
        QVERIFY(world.click(u"recipient d:1000003"_s));
        QVERIFY(world.click(u"sendToRecipients"_s));
        QTRY_VERIFY(world.find(u"member 1000003"_s));

        QVERIFY(world.click(u"detailsBack"_s));
        QVERIFY(world.click(u"manageGroup"_s));
        const QString approval = u"setting 4"_s;
        QTRY_VERIFY(world.find(approval));
        QVERIFY(!world.find(approval)->property("checked").toBool());
        QVERIFY(world.click(approval));
        QTRY_VERIFY(world.find(approval)->property("checked").toBool());
        world.picture(u"group-settings"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void anOrdinaryMemberSeesNoButtonsForOwners()
    {
        World world;
        world.core->tellFakeServer(u"hand over"_s, u"1000002,1000005"_s);
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        QVERIFY(world.click(u"showDetails"_s));
        QTRY_COMPARE(world.text(u"groupName"_s), u"Nhóm Dự án"_s);
        QTRY_VERIFY(world.find(u"showMembers"_s));
        for (const QString &name : {u"openLink"_s, u"manageGroup"_s})
            QVERIFY2(!world.find(name), qPrintable(name));
        QVERIFY(world.click(u"showMembers"_s));
        QTRY_VERIFY(world.find(u"addMembers"_s));
        QVERIFY(!world.find(u"member 1000006"_s));
        QVERIFY(world.click(u"detailsBack"_s));
        QMetaObject::invokeMethod(world.find(u"details"_s), "flick", Q_ARG(double, 0), Q_ARG(double, -9000));
        QVERIFY(world.click(u"leaveGroup"_s));
        QTRY_VERIFY(world.find(u"silently"_s));
        world.picture(u"group-leave"_s);
        QVERIFY(world.click(u"confirmLeave"_s));
        QTRY_VERIFY(!world.find(u"showMembers"_s));
        QTRY_VERIFY(world.contacts.nameOf(u"g:9000001"_s).isEmpty());
        QCOMPARE(world.warnings, QStringList());
    }

    void whatWasSharedIsListed()
    {
        World world;
        QImage photo(320, 240, QImage::Format_RGB32);
        photo.fill(QColor(80, 160, 90));
        const QString path = world.ownFolder.filePath(u"photo.png"_s);
        QVERIFY(photo.save(path));
        for (int i = 1; i <= 8; ++i)
            world.core->tellFakeServer(u"offer file"_s, u"p%1:"_s.arg(i) + path);
        QVERIFY(world.open());
        world.core->tellFakeServer(u"send pictures"_s, u"p1@320x240,p2@320x240,p3@320x240,p4@320x240,p5@320x240,p6@320x240,p7@320x240,p8@320x240"_s);
        world.core->tellFakeServer(u"write"_s, u"1000002:Xem https://example.com/bai-viet?id=1. nhé"_s);
        world.core->tellFakeServer(u"send other"_s, u"share.file:{\"title\":\"Kế hoạch.pdf\",\"href\":\"https://f.zdn.vn/k.pdf\",\"params\":{\"fileSize\":48000}}"_s);
        QTRY_VERIFY(world.messages.rowCount() >= 4);
        QVERIFY(world.click(u"showDetails"_s));
        QTRY_VERIFY(world.find(u"allPictures"_s));
        QTest::qWait(300);
        world.picture(u"details"_s);
        QVERIFY(world.click(u"allPictures"_s));
        QTRY_VERIFY(world.find(u"sharedGrid"_s));
        QTRY_COMPARE(world.find(u"sharedGrid"_s)->property("count").toInt(), 8);
        QTest::qWait(300);
        world.picture(u"shared-pictures"_s);
        QVERIFY(world.click(u"option 1"_s));
        QTRY_COMPARE(world.find(u"sharedList"_s)->property("count").toInt(), 1);
        QVERIFY(world.click(u"option 2"_s));
        QTRY_COMPARE(world.find(u"sharedList"_s)->property("count").toInt(), 1);
        world.picture(u"shared-links"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aPollIsAskedAndAnswered()
    {
        World world;
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        QVERIFY(world.click(u"makePoll"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"pollQuestion"_s));
        world.type(u"Di dau?"_s);
        QVERIFY(world.click(u"pollAnswer 0"_s));
        world.type(u"Bien"_s);
        QVERIFY(world.click(u"pollAnswer 1"_s));
        world.type(u"Bien"_s);
        QVERIFY2(!world.find(u"createPoll"_s)->isEnabled(), "two answers are the same");
        world.type(u" dao"_s);
        QVERIFY(world.click(u"pollAnswer 2"_s));
        world.type(u"Nui"_s);
        QTRY_VERIFY(world.find(u"pollAnswer 3"_s));
        world.picture(u"poll-new"_s);
        QVERIFY(world.click(u"createPoll"_s));
        QTRY_VERIFY(!world.find(u"pollQuestion"_s));
        QTRY_VERIFY(world.find(u"choose Nui"_s));

        QVERIFY(world.click(u"choose Nui"_s));
        const auto chosen = [&](const QString &text) {
            const QQuickItem *option = world.find(u"choose "_s + text);
            return option && option->property("modelData").toMap()[u"ours"_s].toBool();
        };
        QTRY_VERIFY(chosen(u"Nui"_s));
        QVERIFY(world.click(u"choose Bien"_s));
        QTRY_VERIFY(chosen(u"Bien"_s) && !chosen(u"Nui"_s));
        QTest::qWait(250);
        world.picture(u"poll"_s);
        QVERIFY(world.click(u"closePoll"_s));
        QVERIFY(world.click(u"closePoll"_s));
        QTRY_VERIFY(!world.find(u"closePoll"_s) && !world.find(u"choose Nui"_s)->isEnabled());
        QCOMPARE(world.warnings, QStringList());
    }

    void whatAGroupSharedBeforeIsListed()
    {
        World world;
        QTemporaryDir folder;
        QFile old(folder.filePath(u"old"_s));
        QVERIFY(old.open(QFile::WriteOnly) && old.write("what it says") > 0);
        old.close();
        world.core->tellFakeServer(u"shelve"_s, u"file:Biên bản.txt:"_s + old.fileName());
        world.core->tellFakeServer(u"shelve"_s, u"link:Một trang:https://example.com/a"_s);
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        QVERIFY(world.click(u"showDetails"_s));
        QTRY_VERIFY(world.find(u"shared -501"_s));
        QTRY_VERIFY(world.find(u"shared -602"_s));
        // There is no message here that one could go to.
        QVERIFY(!world.find(u"goTo -501"_s));
        const QTemporaryDir downloads;
        Preferences::instance().setFolder(u"downloads"_s, QUrl::fromLocalFile(downloads.path()));
        QVERIFY(world.click(u"shared -501"_s));
        QTRY_VERIFY(QFileInfo::exists(downloads.filePath(u"Biên bản.txt"_s)));
        Preferences::instance().setProperty("downloads", QString());
        QCOMPARE(world.warnings, QStringList());
    }

    void aGroupIsShownAtAGlance()
    {
        World world;
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        QVERIFY(world.click(u"headerFace"_s));
        QTRY_COMPARE(world.text(u"groupCardName"_s), u"Nhóm Dự án"_s);
        QTRY_VERIFY(world.find(u"groupCardManage"_s));
        QTest::qWait(250);
        world.picture(u"group-card"_s);
        // What there is to do is done in the panel.
        QVERIFY(world.click(u"groupCardMembers"_s));
        QTRY_VERIFY(world.find(u"members"_s) && !world.find(u"groupCardName"_s));
        QVERIFY(world.click(u"headerFace"_s));
        QVERIFY(world.click(u"groupCardRename"_s));
        QTRY_VERIFY(world.find(u"groupNewName"_s));
        world.press(Qt::Key_Escape);
        QVERIFY(world.click(u"headerFace"_s));
        QVERIFY(world.click(u"groupCardLeave"_s));
        QTRY_VERIFY(world.find(u"confirmLeave"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void notesStayOnTheBoard()
    {
        World world;
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        QVERIFY(world.click(u"showDetails"_s));
        QVERIFY(world.click(u"showBoard"_s));
        QVERIFY(world.click(u"boardNote"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"noteText"_s));
        world.type(u"Mang ao am"_s);
        QVERIFY(world.click(u"saveNote"_s));
        QTRY_VERIFY(!world.find(u"noteText"_s) && world.find(u"editNote"_s));
        QVERIFY(world.click(u"boardPoll"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"pollQuestion"_s));
        world.type(u"May gio?"_s);
        QVERIFY(world.click(u"pollAnswer 0"_s));
        world.type(u"7"_s);
        QVERIFY(world.click(u"pollAnswer 1"_s));
        world.type(u"8"_s);
        QVERIFY(world.click(u"pollSeveral"_s));
        QVERIFY(world.click(u"createPoll"_s));
        const auto count = [&] { return world.find(u"board"_s)->property("count").toInt(); };
        QTRY_COMPARE(count(), 2);
        // What is pinned stands there too, and each kind has a page of its own.
        world.messages.send(u"Mai 7 giờ có mặt"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        const QQuickItem *list = world.find(u"messageList"_s);
        QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({list->width() - 60, list->height() - 50}).toPoint());
        QTRY_VERIFY(world.find(u"menu pin"_s));
        QVERIFY(world.click(u"menu pin"_s));
        QTRY_COMPARE(count(), 3);
        QVERIFY(world.find(u"board pin 0"_s));
        QTest::qWait(250);
        world.picture(u"board"_s);
        for (const auto &[part, expected] : {std::pair{u"pins"_s, u"board pin 0"_s}, {u"polls"_s, u"choose 7"_s}, {u"notes"_s, u"editNote"_s}}) {
            QVERIFY(world.click(u"board "_s + part));
            QTRY_COMPARE(count(), 1);
            QTRY_VERIFY2(world.find(expected), qPrintable(expected));
            // A poll is shown in the conversation again, and its card there does not offer that.
            if (part == u"polls"_s) {
                const int before = world.messages.rowCount();
                world.picture(u"board-polls"_s);
                QVERIFY(world.click(u"sharePoll"_s));
                QTRY_COMPARE(world.messages.rowCount(), before + 1);
            }
        }
        world.picture(u"board-notes"_s);
        // Notes can be pinned as well, and put before what was there.
        QVERIFY(world.click(u"pinNote"_s));
        QVERIFY(world.click(u"board pins"_s));
        QTRY_COMPARE(count(), 2);
        const QString before = world.text(u"firstPin"_s);
        QVERIFY(world.click(u"boardFirst"_s));
        QTRY_VERIFY(world.text(u"firstPin"_s) != before);
        QTest::qWait(150);
        world.picture(u"board-pins"_s);
        QVERIFY(world.click(u"boardFirst"_s));
        QTRY_COMPARE(world.text(u"firstPin"_s), before);
        QVERIFY(world.click(u"sure boardRelease"_s));
        QVERIFY(world.click(u"yes boardRelease"_s));
        QTRY_COMPARE(count(), 1);
        QVERIFY(world.click(u"board notes"_s));
        QTRY_COMPARE(count(), 1);

        QVERIFY(world.click(u"editNote"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"noteText"_s));
        QCOMPARE(world.text(u"noteText"_s), u"Mang ao am"_s);
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"noteText"_s));
        QVERIFY(world.click(u"sure removeNote"_s));
        QVERIFY(world.click(u"yes removeNote"_s));
        QTRY_COMPARE(count(), 0);
        QVERIFY(world.click(u"board all"_s));
        QTRY_COMPARE(count(), 2);
        QCOMPARE(world.warnings, QStringList());
    }

    void aNewVersionIsOfferedAndFetched()
    {
        World world;
        Updater &updater = Updater::instance();
        updater.start(world.core.get(), u"0.1.0"_s, u"-test-setup"_s, world.ownFolder.filePath(u"update"_s), QDir(world.ownFolder.filePath(u"in stalled"_s)));
        QSignalSpy ready(&updater, &Updater::ready);
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"versionBelow"_s));
        QTRY_VERIFY(world.text(u"version"_s).startsWith(u"Phiên bản "_s));
        // Only looked at, because pressing them opens the browser.
        for (const QString &button : {u"saveLog"_s, u"report"_s, u"openPrivacy"_s})
            QVERIFY(world.find(button));
        // Where the log goes is chosen in a window of the system, so only what comes after it is tried.
        const auto write = [&](const QString &name, const QByteArray &text) {
            QFile file(world.ownFolder.filePath(name));
            return file.open(QFile::WriteOnly) && file.write(text) == text.size();
        };
        QVERIFY(write(u"log.old.txt"_s, "first\n") && write(u"log.txt"_s, "second\n"));
        const QString log = world.ownFolder.filePath(u"log.txt"_s);
        Support::setLog(log);
        auto *support = world.view.engine()->singletonInstance<Support *>("App", "Support");
        QVERIFY(support->placeForLog().fileName().endsWith(u".txt"_s));
        const QString copy = world.ownFolder.filePath(u"copy.txt"_s);
        support->saveLog(QUrl::fromLocalFile(copy));
        QTRY_VERIFY(world.text(u"toast"_s).contains(u"copy.txt"_s));
        QFile copied(copy);
        QVERIFY(copied.open(QFile::ReadOnly));
        QCOMPARE(copied.readAll(), QByteArray("first\nsecond\n"));
        // The log itself is still being written.
        support->saveLog(QUrl::fromLocalFile(log));
        QTRY_COMPARE(world.text(u"toast"_s), words(u"settings.report.notSaved"_s));
        QCOMPARE(QFileInfo(log).size(), 7);
        Support::setLog({});
        const QUrlQuery report(Support::reportPage(u"0.1.0"_s, u"Windows 11 & more"_s));
        QCOMPARE(report.queryItemValue(u"version"_s), u"0.1.0"_s);
        QCOMPARE(report.queryItemValue(u"system"_s, QUrl::FullyDecoded), u"Windows 11 & more"_s);
        QVERIFY(world.click(u"lookForUpdate"_s));
        QTRY_COMPARE(updater.state(), Updater::Current);
        world.core->tellFakeServer(u"publish"_s, u"0.2.0"_s);
        QVERIFY(world.click(u"lookForUpdate"_s));
        QTRY_COMPARE(updater.state(), Updater::Available);
        world.picture(u"update-settings"_s);
        QVERIFY(world.click(u"section-chats"_s));
        QTRY_VERIFY(world.find(u"updateCard"_s));
        world.picture(u"update"_s);
        QVERIFY(world.find(u"getUpdate"_s));
        QVERIFY(world.click(u"laterUpdate"_s));
        QTRY_VERIFY(!world.find(u"updateCard"_s));

        updater.start(world.core.get(), u"0.1.0"_s, u"-test-setup"_s, world.ownFolder.filePath(u"update"_s), QDir(world.ownFolder.filePath(u"in stalled"_s)));
        world.core->tellFakeServer(u"publish"_s, u"0.3.0"_s);
        // It is installed from the page that tells of it, too.
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"versionBelow"_s));
        QVERIFY(world.click(u"lookForUpdate"_s));
        QTRY_VERIFY(world.find(u"getUpdateHere"_s) && !world.find(u"lookForUpdate"_s));
        world.picture(u"update-here"_s);
        QVERIFY(world.click(u"getUpdateHere"_s));
        QTRY_COMPARE(ready.size(), 1);
        QFile installer(ready[0][0].toString());
        QVERIFY(installer.open(QIODevice::ReadOnly));
        QCOMPARE(installer.readAll(), QByteArray("an installer"));
        // It is told where the application is now, last and without marks around it.
        const QString place = QDir::toNativeSeparators(world.ownFolder.filePath(u"in stalled"_s));
        QCOMPARE(ready[0][1].toStringList(), QStringList({u"/S"_s, u"/UPDATE"_s, u"/D="_s + place}));
        // If the system does not let it start, one can try again.
        updater.refused();
        QTRY_VERIFY(world.find(u"getUpdateHere"_s));
        QCOMPARE(world.text(u"getUpdateHere"_s), words(u"app.retry"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void olderMessagesComeFromThePhone()
    {
        World world;
        world.core->tellFakeServer(u"phone"_s, u"asking"_s);
        world.core->tellFakeServer(u"scan"_s);
        QTRY_COMPARE_WITH_TIMEOUT(world.accounts.status(), AccountController::Online, 10'000);
        QVERIFY(world.click(u"wantHistory"_s));
        QTRY_VERIFY(world.find(u"bringHistory"_s));
        world.picture(u"history"_s);
        QVERIFY(world.click(u"bringHistory"_s));
        QTRY_VERIFY(world.text(u"historyState"_s).contains(u"xác nhận đồng bộ"));
        world.picture(u"history-asking"_s);
        QVERIFY(world.click(u"stopHistory"_s));
        QTRY_VERIFY(world.find(u"bringHistory"_s));

        world.core->tellFakeServer(u"phone"_s, u"no"_s);
        QVERIFY(world.click(u"bringHistory"_s));
        QTRY_VERIFY(world.text(u"historyState"_s).contains(u"từ chối"));

        world.core->tellFakeServer(u"phone"_s, u"yes"_s);
        QVERIFY(world.click(u"bringHistory"_s));
        QTRY_VERIFY(world.text(u"historyState"_s).startsWith(u"Xong: 3 "));
        world.picture(u"history-done"_s);
        QVERIFY(world.click(u"section-chats"_s));
        QTRY_COMPARE(world.conversations.rowCount(), 2);
        QCOMPARE(world.accounts.unread(), 0);
        world.messages.setConversationKey(u"d:1000002"_s);
        QTRY_COMPARE(world.newestBody(), u"Mình cũng vậy"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void theHistoryGoesIntoAFileAndBack()
    {
        World world;
        QVERIFY(world.open());
        const QTemporaryDir folder;
        const QUrl file = QUrl::fromLocalFile(folder.filePath(u"lịch sử.semlz"_s));
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"page data"_s));
        QVERIFY(world.click(u"giveToPhone"_s));
        QTRY_VERIFY(world.text(u"phoneBackupState"_s).startsWith(u"Xong: "));
        world.picture(u"phone-backup"_s);
        QVERIFY(world.click(u"writeHistoryFile"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"filePassword"_s));
        world.type(u"mot cau"_s);
        QVERIFY(!world.find(u"useFilePassword"_s)->isEnabled());
        world.type(u" dai"_s);
        QTest::keyClick(&world.view, Qt::Key_Tab);
        world.type(u"mot cau"_s);
        QVERIFY(!world.find(u"useFilePassword"_s)->isEnabled());
        world.type(u" dai"_s);
        QVERIFY(world.find(u"useFilePassword"_s)->isEnabled());
        world.picture(u"history-file-password"_s);
        QVERIFY(world.click(u"useFilePassword"_s));
        QTRY_VERIFY(!world.find(u"filePassword"_s));
        // The dialog of the system cannot be clicked here.
        const auto choose = [&] {
            QMetaObject::invokeMethod(world.find(u"historyFileCard"_s), "chosen", Q_ARG(QVariant, file));
            // Nobody has closed its window, and a desktop would give the focus back.
            if (QWindow *window = QGuiApplication::modalWindow())
                window->close();
            QTRY_VERIFY(!QGuiApplication::modalWindow());
            world.view.requestActivate();
        };
        choose();
        QTRY_COMPARE(world.text(u"historyFileState"_s), u"Xong: tệp có 2 tin nhắn."_s);
        world.picture(u"history-file"_s);
        QVERIFY(world.click(u"section-chats"_s));
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.text(u"historyFileState"_s).startsWith(u"Xong"));
        for (const auto &[password, state] : {std::pair(u"sai"_s, u"Sai mật khẩu"_s), std::pair(u"mot cau dai"_s, u"Xong: đã có đủ 2"_s)}) {
            QVERIFY(world.click(u"takeInHistoryFile"_s));
            choose();
            QTRY_VERIFY(world.view.focusObject() == world.find(u"filePassword"_s));
            world.type(password);
            QVERIFY(world.click(u"useFilePassword"_s));
            QTRY_VERIFY(world.text(u"historyFileState"_s).startsWith(state));
        }
        QCOMPARE(world.warnings, QStringList());
    }

    void theHistoryMovesToAnotherComputer()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"page data"_s));
        QVERIFY(world.clickSetting(u"offerHistory"_s));
        QTRY_VERIFY(world.find(u"movingCode"_s));
        const QString code = world.find(u"movingCode"_s)->property("text").toString();
        QCOMPARE(code.size(), 19);
        world.picture(u"moving-code"_s);
        // Here it is this computer again that comes for it.
        const quint64 taken = world.core->fetchHistory(world.messages.account(), code, u"127.0.0.1"_s);
        QTRY_VERIFY(world.text(u"movingState"_s).startsWith(u"Xong: máy kia đã có 2"));
        QVERIFY(QTest::qWaitFor([&] { return world.core->takeSize(taken) == 2; })); // It can only be asked once.
        QVERIFY(world.clickSetting(u"askForHistory"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"enterMovingCode"_s));
        QVERIFY(!world.find(u"fetchHistory"_s)->isEnabled());
        world.type(u"abcd"_s);
        world.picture(u"moving-enter"_s);
        QVERIFY(world.clickSetting(u"fetchHistory"_s));
        QTRY_COMPARE(world.text(u"movingState"_s), u"Mã không đúng."_s);
        QVERIFY(world.clickSetting(u"offerHistory"_s));
        QVERIFY(world.clickSetting(u"stopMoving"_s));
        QTRY_VERIFY(world.find(u"offerHistory"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aGroupIsMade()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY(world.click(u"section-people"_s));
        QVERIFY(world.click(u"people groups"_s));
        QVERIFY(world.click(u"newGroup"_s));
        QTRY_VERIFY(world.view.focusObject() == world.find(u"recipientName"_s));
        world.type(u"Di bien"_s);
        QVERIFY(world.click(u"recipient d:1000002"_s));
        QVERIFY(world.click(u"recipient d:1000003"_s));
        world.picture(u"group-new"_s);
        QVERIFY(world.click(u"sendToRecipients"_s));
        QTRY_VERIFY(world.messages.conversationKey().startsWith(u"g:"));
        QCOMPARE(world.contacts.nameOf(world.messages.conversationKey()), u"Di bien"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aLinkLeadsIntoAGroup()
    {
        World world;
        world.core->tellFakeServer(u"offer group"_s, u"open1:Hội sách"_s);
        world.core->tellFakeServer(u"offer group"_s, u"wait1:Hội kín"_s);
        QVERIFY(world.open());
        const auto choose = [&](const QString &link) {
            QMetaObject::invokeMethod(world.find(u"messageList"_s), "linkChosen", Q_ARG(QString, link));
        };
        choose(u"https://zalo.me/g/wait1"_s);
        QVERIFY(world.click(u"joinGroup"_s));
        QTRY_VERIFY(world.find(u"toast"_s));
        QTRY_VERIFY(!world.find(u"joinGroup"_s));
        choose(u"https://zalo.me/g/open1?from=x"_s);
        QTRY_VERIFY(world.find(u"joinGroup"_s));
        world.picture(u"group-join"_s);
        QVERIFY(world.click(u"joinGroup"_s));
        QTRY_COMPARE(world.messages.conversationKey(), u"g:9000007"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void peopleAreShownWithTheirPictures()
    {
        World world;
        QImage face(200, 200, QImage::Format_RGB32);
        face.fill(QColor(200, 120, 60));
        const QString path = world.ownFolder.filePath(u"face.png"_s);
        QVERIFY(face.save(path));
        world.core->tellFakeServer(u"avatar"_s, path);
        QVERIFY(world.open());
        QTRY_VERIFY(!world.conversations.avatarOf(u"d:1000002"_s).isEmpty());
        QTRY_VERIFY(!world.messages.index(0).data(MessageModel::SenderAvatarRole).toString().isEmpty());
        QTest::qWait(300);
        world.picture(u"faces"_s);
        const QImage window = world.view.grabWindow();
        QCOMPARE(window.pixelColor((QPointF(64 + 18 + 22, 64 + 34 + 34) * window.devicePixelRatio()).toPoint()), QColor(200, 120, 60));
        const QString usual = PictureProvider::parts(world.conversations.avatarOf(u"d:1000002"_s)).second;
        world.core->tellFakeServer(u"offer file"_s, u"large.png:"_s + path);
        world.core->tellFakeServer(u"large avatar"_s, usual.section(u'/', 0, -2) + u"/large.png"_s);
        // Both pictures of a person can be looked at.
        QVERIFY(world.click(u"headerFace"_s));
        QTRY_VERIFY(world.find(u"personPicture"_s) && !world.text(u"personName"_s).isEmpty());
        QTRY_VERIFY(!world.find(u"personPicture"_s)->property("source").toString().isEmpty());
        for (const QString &name : {u"personPicture"_s, u"personCover"_s}) {
            QVERIFY(world.click(name));
            QTRY_VERIFY(world.find(u"viewed"_s));
            QTRY_COMPARE(world.find(u"viewed"_s)->property("status").toInt(), 1);
            QTest::qWait(200);
            world.picture(u"look-at-"_s + name);
            QVERIFY(world.click(u"savePicture"_s));
            QTRY_VERIFY(!world.text(u"toast"_s).isEmpty());
            world.press(Qt::Key_Escape);
            QTRY_VERIFY(!world.find(u"viewed"_s));
            QVERIFY2(world.find(u"personName"_s), "only the picture is closed");
        }
        // Where the two lie over each other, the upper one is meant. Beside its circle it is the cover again.
        for (const auto &[place, isFace] : {std::pair{QPointF(42, 12), true}, {QPointF(20, 25), true}, {QPointF(2, 2), false}}) {
            QTest::mouseClick(&world.view, Qt::LeftButton, {}, world.find(u"personPicture"_s)->mapToScene(place).toPoint());
            QTRY_VERIFY(world.find(u"viewed"_s));
            QTRY_COMPARE(world.find(u"viewed"_s)->property("status").toInt(), 1);
            QTest::qWait(200);
            const QString source = world.find(u"viewed"_s)->property("source").toString();
            QCOMPARE(PictureProvider::parts(source).second.endsWith(u"/large.png"_s), isFace);
            world.press(Qt::Key_Escape);
            QTRY_VERIFY(!world.find(u"viewed"_s));
        }
        // If the large one cannot be had, the usual one has to do.
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"personName"_s));
        world.core->tellFakeServer(u"large avatar"_s, u"https://not-ours.example/large.jpg"_s);
        QVERIFY(world.click(u"headerFace"_s));
        QTRY_VERIFY(world.find(u"personPicture"_s) && !world.text(u"personName"_s).isEmpty());
        QTRY_VERIFY(!world.find(u"personPicture"_s)->property("source").toString().isEmpty());
        QVERIFY(world.click(u"personPicture"_s));
        QTRY_VERIFY(world.find(u"viewer"_s) || world.find(u"viewed"_s));
        QTRY_VERIFY(world.find(u"viewed"_s)->implicitWidth() > 0);
        QCOMPARE(world.find(u"viewed"_s)->property("status").toInt(), 1);
        world.press(Qt::Key_Escape);
        world.warnings.removeIf([](const QString &warning) { return warning.contains(u"no picture"_s); });
        QCOMPARE(world.warnings, QStringList());
    }

    void friendsWhoAreHereAreSeen()
    {
        World world;
        world.core->tellFakeServer(u"last seen"_s, u"1000002:1"_s);
        world.core->tellFakeServer(u"last seen"_s, u"1000003:75"_s);
        QVERIFY(world.open());
        QTRY_COMPARE(world.text(u"presence"_s), u"Đang hoạt động"_s);
        QVERIFY(world.find(u"here d:1000002"_s) && !world.find(u"here d:1000003"_s));
        QVERIFY(world.find(u"hereInHeader"_s));
        world.picture(u"presence"_s);
        world.messages.setConversationKey(u"d:1000003"_s);
        QTRY_COMPARE(world.text(u"presence"_s), u"Hoạt động 1 giờ trước"_s);
        QVERIFY(!world.find(u"hereInHeader"_s));
        world.messages.setConversationKey(u"g:9000001"_s);
        QTRY_VERIFY(!world.find(u"presence"_s));
        // Not for those who do not want to know.
        Preferences::instance().setProperty("showPresence", false);
        QTRY_VERIFY(!world.find(u"here d:1000002"_s));
        Preferences::instance().setProperty("showPresence", true);
        QTRY_VERIFY(world.find(u"here d:1000002"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void whatLiesOnTopIsTheOnlyThingClicked()
    {
        World world;
        QImage face(200, 200, QImage::Format_RGB32);
        face.fill(QColor(200, 120, 60));
        const QString path = world.ownFolder.filePath(u"face.png"_s);
        QVERIFY(face.save(path));
        world.core->tellFakeServer(u"avatar"_s, path);
        QVERIFY(world.open());
        const QString key = world.messages.conversationKey();
        const auto rowOf = [&](int n) {
            const QQuickItem *list = world.find(u"conversations"_s);
            return list->mapToScene({list->width() - 12, 35.0 + 70 * n}).toPoint();
        };
        QStringList through;
        const auto tryAt = [&](QPoint place, const QString &what) {
            QTest::mouseClick(&world.view, Qt::LeftButton, {}, place);
            QTest::qWait(60);
            if (world.messages.conversationKey() != key)
                through.append(what);
            world.messages.setConversationKey(key);
        };
        // The card reaches over the list.
        QVERIFY(world.click(u"headerFace"_s));
        QTRY_VERIFY(world.find(u"personCover"_s) && !world.find(u"personCover"_s)->property("source").toString().isEmpty());
        QTest::qWait(250);
        for (int n = 0; n < 2; ++n) {
            const bool onCard = world.find(u"personCover"_s)->mapToScene({0, 0}).x() < rowOf(n).x();
            QVERIFY(onCard);
            tryAt(rowOf(n), u"card %1"_s.arg(n));
            if (world.find(u"viewed"_s)) {
                // Closed by a click beside the picture, which is over the list as well.
                tryAt({100, rowOf(1).y()}, u"viewer %1"_s.arg(n));
                QTRY_VERIFY(!world.find(u"viewed"_s));
            }
        }
        QCOMPARE(through, QStringList());
        QVERIFY(world.find(u"personName"_s));
        // The button lies over the cover.
        QVERIFY(world.click(u"closePerson"_s));
        QTRY_VERIFY(!world.find(u"personName"_s));
        QVERIFY(!world.find(u"viewed"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void theBarPullsMessagesEvenly()
    {
        World world;
        QVERIFY(world.open());
        for (int n = 0; n < 300; ++n)
            world.core->tellFakeServer(u"write"_s, u"%1 "_s.arg(n) + u"chữ dài ngắn khác nhau "_s.repeated(1 + (n * 7) % 23));
        QQuickItem *list = world.find(u"messageList"_s);
        const auto text = [&](int row) { return world.messages.index(row).data(MessageModel::BodyRole).toString(); };
        QTRY_VERIFY_WITH_TIMEOUT(text(0).startsWith(u"299 "), 20000);
        QTRY_COMPARE(list->property("toNewest").toReal(), 0.0);
        // The number of the message in the middle of the view.
        const auto middle = [&] {
            int row = -1;
            QMetaObject::invokeMethod(list, "indexAt", Q_RETURN_ARG(int, row), Q_ARG(qreal, 1), Q_ARG(qreal, list->property("contentY").toReal() + list->height() / 2));
            return row < 0 ? -1 : text(row).section(u' ', 0, 0).toInt();
        };
        const auto *bar = world.find(u"messageBar"_s);
        QVERIFY(bar);
        const auto handle = [&] { return bar->mapToScene({bar->width() / 2, (bar->property("position").toReal() + bar->property("size").toReal() / 2) * bar->height()}).toPoint(); };
        const QPoint begin = handle();
        QTest::mousePress(&world.view, Qt::LeftButton, {}, begin);
        int before = middle();
        QVERIFY(before > 280);
        for (int n = 1; n <= 40; ++n) {
            QTest::mouseMove(&world.view, begin - QPoint(0, n * 5));
            QTest::qWait(10);
            const int now = middle();
            QVERIFY2(now >= 0 && now <= before && before - now < 12, qPrintable(u"%1 after %2"_s.arg(now).arg(before)));
            before = now;
        }
        QVERIFY(before < 265);
        QTest::mouseRelease(&world.view, Qt::LeftButton, {}, begin - QPoint(0, 200));
        QTest::qWait(50);
        QVERIFY2((handle() - begin + QPoint(0, 200)).manhattanLength() < 12, "it stays where it was let go");
        // Down to the end again.
        const QPoint held = handle();
        QTest::mousePress(&world.view, Qt::LeftButton, {}, held);
        QTest::mouseMove(&world.view, begin + QPoint(0, 30));
        QTest::qWait(20);
        QTest::mouseMove(&world.view, begin + QPoint(0, 60));
        QTest::mouseRelease(&world.view, Qt::LeftButton, {}, begin + QPoint(0, 60));
        QTRY_VERIFY(list->property("toNewest").toReal() < 1);
        QCOMPARE(world.warnings, QStringList());
    }

    void theWheelGlides()
    {
        World world;
        QVERIFY(world.open());
        for (int n = 0; n < 100; ++n)
            world.core->tellFakeServer(u"write"_s, u"%1 "_s.arg(n) + u"chữ dài ngắn khác nhau "_s.repeated(1 + (n * 7) % 23));
        QTRY_VERIFY_WITH_TIMEOUT(world.messages.index(0).data(MessageModel::BodyRole).toString().startsWith(u"99 "), 20000);
        QQuickItem *list = world.find(u"messageList"_s);
        QTRY_COMPARE(list->property("toNewest").toReal(), 0.0);
        const QPoint at = list->mapToScene({200, 300}).toPoint();
        const auto turn = [&](int notch) {
            QWheelEvent wheel(at, world.view.mapToGlobal(at), {}, {0, notch}, Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false);
            QCoreApplication::sendEvent(&world.view, &wheel);
        };
        const auto away = [&] { return list->property("toNewest").toReal(); };
        // How far what is seen has moved. The height of everything is no measure, for it is guessed again and again.
        QQuickItem *seen = nullptr;
        qreal place = 0;
        const auto look = [&] {
            QMetaObject::invokeMethod(list, "itemAt", Q_RETURN_ARG(QQuickItem *, seen), Q_ARG(qreal, 1), Q_ARG(qreal, list->property("contentY").toReal() + 150));
            place = seen ? seen->mapToItem(list, QPointF(0, seen->height())).y() : -1;
        };
        const auto moved = [&] {
            const qreal way = seen ? seen->mapToItem(list, QPointF(0, seen->height())).y() - place : -1;
            look();
            return way;
        };
        qreal whole = 0;
        look();
        for (int n = 0; n < 6; ++n) {
            turn(120);
            for (int wait = 0; wait < 3; ++wait) {
                QTest::qWait(25);
                const qreal way = moved();
                QVERIFY2(way > 1 && way < 150, qPrintable(u"%1 after notch %2"_s.arg(way).arg(n)));
                whole += way;
            }
        }
        for (int wait = 0; wait < 60; ++wait) {
            QTest::qWait(16);
            whole += moved();
        }
        const qreal expected = 6 * 36 * QGuiApplication::styleHints()->wheelScrollLines();
        QVERIFY2(qAbs(whole - expected) < 4, qPrintable(u"%1 instead of %2"_s.arg(whole).arg(expected)));
        // Back to the end, and not beyond it.
        for (int n = 0; n < 9; ++n)
            turn(-120);
        QTRY_VERIFY(away() < 1);
        QTest::qWait(100);
        QVERIFY(away() > -1);
        QCOMPARE(world.warnings, QStringList());
    }

    void namesCallPeopleInAGroup()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"write in group"_s, u"Chiều nay mấy giờ họp?"_s);
        QTRY_COMPARE(world.conversations.rowCount(), 3);
        world.messages.setConversationKey(u"g:9000001"_s);
        QTRY_COMPARE(world.messages.rowCount(), 1);
        QTRY_COMPARE(world.view.focusObject(), world.find(u"input"_s));
        world.type(u"@quan"_s);
        QTRY_VERIFY(world.find(u"mentions"_s));
        world.picture(u"mentions"_s);
        world.press(Qt::Key_Return);
        const auto input = [&] { return world.find(u"input"_s)->property("text").toString(); };
        QTRY_COMPARE(input(), u"@Trần Quang "_s);
        world.type(u"va @"_s);
        QTRY_VERIFY(world.find(u"mentions"_s));
        world.press(Qt::Key_Return);
        QTRY_COMPARE(input(), u"@Trần Quang va @Tất cả "_s);
        // A name that was only typed calls nobody, and does not look as if it did.
        world.type(u"@Quang "_s);
        const auto *document = world.find(u"input"_s)->property("textDocument").value<QQuickTextDocument *>()->textDocument();
        const auto isMarked = [&](int at) {
            const auto ranges = document->firstBlock().layout()->formats();
            return std::ranges::any_of(ranges, [&](const QTextLayout::FormatRange &range) {
                return at >= range.start && at < range.start + range.length && range.format.fontUnderline() && range.format.fontWeight() == QFont::Bold;
            });
        };
        QVERIFY(isMarked(0) && isMarked(10) && !isMarked(12) && isMarked(16) && !isMarked(24));
        world.picture(u"mentions-written"_s);
        for (int n = 0; n < 7; ++n)
            world.press(Qt::Key_Backspace);
        world.type(u"3 gio & 5 phut"_s);
        QTRY_VERIFY(!world.find(u"mentions"_s));
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QCOMPARE(world.messages.index(0).data(MessageModel::StyledRole),
                 u"<a href=\"person:1000005\"><b>@Trần Quang</b></a> va <b>@Tất cả</b> 3 gio &amp; 5 phut"_s);
        QTest::qWait(100);
        world.picture(u"mentioned"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void theOtherSideIsSeenWritingAndReading()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"write slowly"_s);
        QTRY_VERIFY(world.find(u"typing"_s));
        QCOMPARE(world.text(u"typing"_s), u"Đỗ Ngọc Ánh đang nhập…"_s);
        // Right above where one writes oneself.
        const auto edge = [&](const QString &name, qreal part) {
            const QQuickItem *item = world.find(name);
            return item->mapToScene({0, item->height() * part}).y();
        };
        QVERIFY(edge(u"typing"_s, 1) <= edge(u"composer"_s, 0));
        QVERIFY(edge(u"composer"_s, 0) - edge(u"typing"_s, 1) < 12);
        world.type(u"ok"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QVERIFY(world.messages.typing());
        world.core->tellFakeServer(u"see"_s);
        QTRY_COMPARE(world.messages.index(0).data(MessageModel::ReachedRole).toInt(), int(MessageRow::Eyes));
        world.picture(u"typing"_s);
        // What was being written has arrived.
        world.core->tellFakeServer(u"write"_s, u"xong"_s);
        QTRY_VERIFY(!world.messages.typing());
        QCOMPARE(world.warnings, QStringList());
    }

    void itIsToldWhoWritesInAGroup()
    {
        World world;
        QVERIFY(world.open());
        world.messages.setConversationKey(u"g:9000001"_s);
        const auto writes = [&](const QString &who) { world.core->tellFakeServer(u"write slowly in group"_s, who); };
        writes(u"1000005"_s);
        QTRY_VERIFY(world.find(u"typing"_s));
        QTRY_COMPARE(world.text(u"typing"_s), u"Trần Quang đang nhập…"_s);
        writes(u"1000002"_s);
        QTRY_COMPARE(world.text(u"typing"_s), u"Trần Quang, Đỗ Ngọc Ánh đang nhập…"_s);
        world.picture(u"typing-in-group"_s);
        writes(u"1000006"_s);
        QTRY_COMPARE(world.text(u"typing"_s), u"3 người đang nhập…"_s);
        // Whoever has sent something is no longer writing it. The others go on.
        world.core->tellFakeServer(u"write in group"_s, u"xong"_s);
        QTRY_COMPARE(world.text(u"typing"_s), u"Trần Quang, Lê Phúc đang nhập…"_s);
        world.messages.setConversationKey(u"d:1000002"_s);
        QTRY_VERIFY(!world.find(u"typing"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void messagesAreFoundAndVisited()
    {
        World world;
        QVERIFY(world.open());
        for (int n = 1; n <= 90; ++n)
            world.core->tellFakeServer(u"write"_s, n == 5 ? u"Tuần này họp dự án dời sang thứ ba"_s : u"tin số %1"_s.arg(n));
        QTRY_COMPARE_WITH_TIMEOUT(world.newestBody(), u"tin số 90"_s, 10'000);
        QVERIFY(world.click(u"search"_s));
        world.type(u"hop du"_s);
        QTRY_VERIFY(world.find(u"hit"_s));
        QCOMPARE(world.find(u"hits"_s)->property("count").toInt(), 1);
        QVERIFY(world.click(u"hit"_s));
        const auto sought = [&] {
            for (int row = 0; row < world.messages.rowCount(); ++row) {
                if (world.messages.index(row).data(MessageModel::BodyRole).toString().startsWith(u"Tuần này họp"))
                    return row;
            }
            return -1;
        };
        QTRY_VERIFY(sought() >= 0);
        QTRY_VERIFY(world.find(u"toNewest"_s));
        QTest::qWait(150);
        world.picture(u"found"_s);
        QVERIFY(world.click(u"toNewest"_s));
        QTRY_COMPARE(world.newestBody(), u"tin số 90"_s);

        // People as well, and one conversation alone.
        world.find(u"search"_s)->forceActiveFocus();
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"hits"_s));
        world.type(u"phuong"_s);
        QTRY_VERIFY(world.find(u"foundPerson"_s));
        QVERIFY(world.click(u"foundPerson"_s));
        QTRY_COMPARE(world.messages.conversationKey(), u"d:1000003"_s);
        QTRY_VERIFY(!world.find(u"hits"_s));
        QVERIFY(world.click(u"searchHere"_s));
        world.type(u"tin"_s);
        QTRY_VERIFY(world.find(u"searchEverywhere"_s));
        QTest::qWait(500);
        QCOMPARE(world.find(u"hits"_s)->property("count").toInt(), 0);
        QVERIFY(world.click(u"searchEverywhere"_s));
        QTRY_VERIFY(world.find(u"hits"_s)->property("count").toInt() > 50);
        QCOMPARE(world.warnings, QStringList());
    }

    void nothingIsDrawnFasterThanTheDisplayUnlessWanted()
    {
        QCOMPARE(frameCeiling(0, 60), 63.0);
        QCOMPARE(frameCeiling(0, 120), 126.0);
        QCOMPARE(frameCeiling(30, 60), 30.0);
        QCOMPARE(frameCeiling(60, 59.94), 59.94 * 1.05);
        QCOMPARE(frameCeiling(999, 120), 126.0);
        QCOMPARE(frameCeiling(1, 60), 10.0); // Written into the file by hand.
        QCOMPARE(frameCeiling(0, 0), 63.0); // A display that does not say.
        QCOMPARE(frameCeiling(-1, 60), 0.0);
    }

    void choicesTakeEffectAtOnce()
    {
        World world;
        QVERIFY(world.open());
        const auto choice = [](const char *name) { return Preferences::instance().property(name); };
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"page looks"_s));
        QVERIFY(world.click(u"option 20"_s));
        QCOMPARE(choice("textSize").toInt(), 20);
        QVERIFY(!world.find(u"ownFrameRate"_s));
        QVERIFY(world.clickSetting(u"option 60"_s));
        QCOMPARE(choice("frameRate").toInt(), 60);
        QVERIFY(world.click(u"ownFrameRate"_s));
        world.press(Qt::Key_A, Qt::ControlModifier);
        world.type(u"144"_s);
        QCOMPARE(choice("frameRate").toInt(), 144);
        QVERIFY(world.clickSetting(u"option 60"_s));
        QCOMPARE(choice("frameRate").toInt(), 144);
        world.picture(u"settings-own-rate"_s);
        QVERIFY(world.clickSetting(u"option -1"_s));
        QCOMPARE(choice("frameRate").toInt(), -1);
        QVERIFY(!world.find(u"ownFrameRate"_s));
        world.picture(u"settings-no-limit"_s);
        QVERIFY(world.clickSetting(u"option 0"_s));
        QCOMPARE(choice("frameRate").toInt(), 0);
        world.picture(u"settings-looks"_s);
        QVERIFY(world.click(u"page account"_s));
        // Kept by the service, unlike the one below.
        QTRY_VERIFY(world.accounts.settingsKnown());
        const auto kept = [&](const QString &name) { return world.accounts.settings().value(name).toInt(); };
        QCOMPARE(kept(u"display_seen_status"_s), 1);
        world.core->tellFakeServer(u"refuse"_s, u"1"_s);
        QVERIFY(world.clickSetting(u"setting display_seen_status"_s));
        QTRY_COMPARE(world.text(u"toast"_s), u"Không đổi được cài đặt. Hãy thử lại."_s);
        QVERIFY(world.find(u"setting display_seen_status"_s)->property("checked").toBool());
        world.core->tellFakeServer(u"refuse"_s, u""_s);
        QVERIFY(world.clickSetting(u"setting display_seen_status"_s));
        QTRY_COMPARE(kept(u"display_seen_status"_s), 0);
        QVERIFY(!world.find(u"setting display_seen_status"_s)->property("checked").toBool());
        world.picture(u"settings-account"_s);
        QVERIFY(world.clickSetting(u"setting accept_stranger_call"_s));
        QVERIFY(world.click(u"menu accept_stranger_call 4"_s));
        QTRY_COMPARE(kept(u"accept_stranger_call"_s), 4);
        QTRY_COMPARE(world.text(u"setting accept_stranger_call"_s), u"Bạn bè và người từng liên hệ"_s);
        QVERIFY(world.clickSetting(u"tellSeen"_s));
        QCOMPARE(choice("tellSeen").toBool(), false);
        QTRY_COMPARE(world.messages.property("tellSeen").toBool(), false);
        world.picture(u"settings-privacy"_s);
        QVERIFY(world.clickSetting(u"takeCalls"_s));
        QCOMPARE(choice("takeCalls").toBool(), false);
        QVERIFY(!choice("fetchAhead").toBool());
        QVERIFY(world.clickSetting(u"fetchAhead"_s));
        QVERIFY(choice("fetchAhead").toBool());
        Preferences::instance().setProperty("fetchAhead", false);
        QVERIFY(world.click(u"page calls"_s));
        QTRY_COMPARE(world.call.devices().value(u"camera"_s).toList().size(), 2);
        QCOMPARE(world.text(u"choose microphone"_s), u"Theo hệ thống"_s);
        QVERIFY(world.click(u"choose microphone"_s));
        world.picture(u"settings-devices"_s);
        QVERIFY(world.click(u"menu microphone 2"_s));
        QCOMPARE(choice("microphone").toString(), u"test-2"_s);
        QCOMPARE(world.text(u"choose microphone"_s), u"Test 2"_s);
        QCOMPARE(choice("loudspeaker").toString(), QString());
        world.picture(u"settings-calls"_s);
        QVERIFY(world.click(u"page data"_s));
        QCOMPARE(choice("logDays").toInt(), 14);
        QVERIFY(world.clickSetting(u"option 0"_s));
        QCOMPARE(choice("pictureRoom").toInt(), 0);
        QVERIFY(world.clickSetting(u"option 2048"_s));
        QCOMPARE(choice("pictureRoom").toInt(), 2048);
        QVERIFY(world.clickSetting(u"option 30"_s));
        QVERIFY(world.clickSetting(u"option 50"_s));
        QCOMPARE(choice("logDays").toInt(), 30);
        QCOMPARE(choice("logSize").toInt(), 50);
        for (const QString &page : {u"account"_s, u"data"_s, u"about"_s}) {
            QVERIFY(world.click(u"page "_s + page));
            QTest::qWait(60);
            world.picture(u"settings-"_s + page);
        }
        QVERIFY(world.click(u"section-chats"_s));
        QTRY_VERIFY(world.find(u"messageList"_s));
        world.picture(u"large-text"_s);
        Preferences::instance().reset();
        Preferences::instance().setProperty("language", u"vi"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aFilmIsWatched()
    {
        World world;
        QVERIFY(world.open());
        world.core->tellFakeServer(u"send film"_s, QStringLiteral(TEST_DATA "/film.mp4"));
        QTRY_COMPARE(world.messages.rowCount(), 2);
        const QQuickItem *list = world.find(u"messageList"_s);
        const auto openIt = [&] {
            QTest::mouseClick(&world.view, Qt::LeftButton, {}, list->mapToScene({140, list->height() - 70}).toPoint());
        };
        QTest::qWait(100);
        world.picture(u"film-bubble"_s);
        openIt();
        QTRY_VERIFY(world.find(u"film"_s));
        const QQuickItem *film = world.find(u"film"_s);
        QTRY_VERIFY(film->property("playing").toBool());
        QCOMPARE(film->property("size").toSize(), QSize(160, 90));
        QTRY_VERIFY(film->property("place").toDouble() > 0.2);
        QVERIFY(world.click(u"playFilm"_s));
        QTRY_VERIFY(!film->property("playing").toBool());
        world.picture(u"film"_s);
        // The pattern has colours, so the picture is really there.
        const QImage seen = world.view.grabWindow();
        const QPoint middle = film->mapToScene({film->width() / 2, film->height() / 4}).toPoint();
        QVERIFY(seen.pixelColor(middle * seen.devicePixelRatio()).saturation() > 100);
        // The message under it is not meant.
        QTest::mouseClick(&world.view, Qt::RightButton, {}, list->mapToScene({130, list->height() - 60}).toPoint());
        QTest::qWait(100);
        QVERIFY(!world.find(u"menu forward"_s));
        QVERIFY(world.click(u"muteFilm"_s));
        QVERIFY(film->property("silent").toBool());
        QVERIFY(world.click(u"muteFilm"_s));
        QVERIFY(!film->property("silent").toBool());
        QVERIFY(world.click(u"filmSpeed"_s));
        QTRY_VERIFY(world.find(u"menu speed 2"_s));
        QTest::qWait(100);
        world.picture(u"film-speed"_s);
        QVERIFY(world.click(u"menu speed 2"_s));
        QCOMPARE(film->property("speed").toDouble(), 2.0);
        // Over the whole display and back, whatever the window was before.
        world.view.showMaximized();
        QVERIFY(world.click(u"wholeFilm"_s));
        QTRY_COMPARE(world.view.visibility(), QWindow::FullScreen);
        QTRY_VERIFY(film->width() > 160);
        world.press(Qt::Key_Escape);
        QTRY_COMPARE(world.view.visibility(), QWindow::Maximized);
        QVERIFY(world.find(u"film"_s));
        world.view.showNormal();
        world.press(Qt::Key_Left);
        QTRY_COMPARE(film->property("place").toDouble(), 0.0);
        world.press(Qt::Key_Space);
        QTRY_VERIFY(film->property("playing").toBool());
        QTRY_VERIFY(!film->property("playing").toBool()); // It ends by itself.
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"film"_s));

        world.core->tellFakeServer(u"send film"_s, QStringLiteral(TEST_DATA "/moving.gif"));
        QTRY_VERIFY(world.find(u"moving"_s));
        QTRY_VERIFY(world.find(u"moving"_s)->property("playing").toBool());
        // It is half a second long, and goes on.
        QTest::qWait(900);
        QVERIFY(world.find(u"moving"_s)->property("playing").toBool());
        world.picture(u"moving"_s);

        world.core->tellFakeServer(u"send film"_s, QStringLiteral(TEST_DATA "/tone.aac"));
        QTRY_COMPARE(world.messages.rowCount(), 4);
        QTest::qWait(100);
        openIt();
        QTRY_COMPARE(world.text(u"filmStatus"_s), u"Không phát được video này ở đây."_s);
        QVERIFY(world.click(u"closeFilm"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void messagesArePassedOnToOthers()
    {
        World world;
        QVERIFY(world.open());
        const QQuickItem *list = world.find(u"messageList"_s);
        const QPoint place = list->mapToScene({200, list->height() - 60}).toPoint();
        QTest::mouseMove(&world.view, place);
        QTest::mouseClick(&world.view, Qt::RightButton, {}, place);
        QVERIFY(world.click(u"menu forward"_s));
        QTRY_VERIFY(world.find(u"recipient d:1000003"_s));
        QVERIFY(!world.find(u"sendToRecipients"_s)->isEnabled());
        QTRY_COMPARE(world.view.focusObject(), world.find(u"recipientSearch"_s));
        world.insert(u"vo vy"_s);
        QTRY_COMPARE(world.find(u"recipientList"_s)->property("count").toInt(), 1);
        QVERIFY(world.click(u"recipient d:1000004"_s));
        world.find(u"recipientSearch"_s)->setProperty("text", QString());
        QVERIFY(world.click(u"recipient d:1000003"_s));
        world.picture(u"forwarding"_s);
        QVERIFY(world.click(u"sendToRecipients"_s));
        QTRY_COMPARE(world.text(u"toast"_s), u"Đã chuyển tiếp"_s);
        QTRY_COMPARE(world.conversations.rowCount(), 3);
        for (const QString &key : {u"d:1000003"_s, u"d:1000004"_s}) {
            world.messages.setConversationKey(key);
            QTRY_COMPARE(world.newestBody(), u"Chiều nay bạn qua văn phòng được không?"_s);
            QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        }

        QVERIFY(world.click(u"sendContact"_s));
        QTRY_VERIFY(world.find(u"recipientSearch"_s));
        QTRY_COMPARE(world.view.focusObject(), world.find(u"recipientSearch"_s));
        // At once, before the list has been drawn again.
        world.insert(u"anh"_s);
        world.press(Qt::Key_Return);
        QVERIFY(world.find(u"sendToRecipients"_s)->isEnabled());
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.messages.index(0).data(MessageModel::KindRole).toInt(), int(MessageModel::Contact));
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QCOMPARE(world.messages.index(0).data(MessageModel::NameRole).toString(), u"Đỗ Ngọc Ánh"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aVoiceMessageIsRecordedAndSent()
    {
        World world;
        QVERIFY(world.open());
        world.insert(u"còn dở"_s);
        QVERIFY(world.click(u"record"_s));
        QTRY_VERIFY(world.find(u"recording"_s));
        QTRY_COMPARE(world.view.focusObject(), world.find(u"recording"_s));
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"recording"_s));
        QTRY_COMPARE(world.view.focusObject(), world.find(u"input"_s));

        QVERIFY(world.click(u"record"_s));
        QTRY_VERIFY(world.find(u"recording"_s));
        QVERIFY(world.click(u"send"_s));
        QTRY_COMPARE(world.text(u"toast"_s), u"Bản ghi quá ngắn."_s);
        QCOMPARE(world.messages.rowCount(), 1);

        QVERIFY(world.click(u"record"_s));
        QTRY_COMPARE(world.text(u"recordingTime"_s), u"0:01"_s);
        world.picture(u"recording"_s);
        QVERIFY(world.click(u"send"_s));
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QCOMPARE(world.messages.index(0).data(MessageModel::KindRole).toInt(), int(MessageModel::Voice));
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        // What was being written is still there.
        QCOMPARE(world.find(u"input"_s)->property("text").toString(), u"còn dở"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aPartOfTheScreenIsCutOutAndOffered()
    {
        World world;
        QVERIFY(world.open());
        auto *grab = world.find(u"composer"_s)->findChild<QObject *>(u"screenCutter"_s)->property("grab").value<ScreenGrab *>();
        QVERIFY(grab);
        QImage screen(800, 600, QImage::Format_RGB32);
        screen.fill(Qt::darkGray);
        QPainter(&screen).fillRect(200, 150, 400, 300, Qt::green);
        const auto cover = [] {
            for (QWindow *window : QGuiApplication::topLevelWindows()) {
                if (window->objectName() == u"cover" && window->isVisible())
                    return qobject_cast<QQuickWindow *>(window);
            }
            return static_cast<QQuickWindow *>(nullptr);
        };
        grab->show({screen}, {QGuiApplication::primaryScreen()});
        QTRY_VERIFY(cover() && cover()->activeFocusItem());
        QTest::keyClick(cover(), Qt::Key_Escape);
        QTRY_VERIFY(!cover());
        world.view.requestActivate();
        QSignalSpy refused(grab, &ScreenGrab::refused);
        world.press(Qt::Key_S, Qt::ControlModifier | Qt::ShiftModifier);
        // There may be no screen to take here, which is also an answer.
        QTRY_VERIFY(cover() || !refused.isEmpty());
        grab->forget();
        QTRY_VERIFY(!cover());
        QVERIFY(!world.find(u"attachedCount"_s));

        grab->show({screen}, {QGuiApplication::primaryScreen()});
        QTRY_VERIFY(cover());
        QQuickWindow *window = cover();
        QVERIFY(QTest::qWaitForWindowExposed(window));
        QTRY_VERIFY(window->activeFocusItem() && window->width() > 100);
        QTest::qWait(50);
        const auto at = [&](double x, double y) { return QPoint(int(window->width() * x), int(window->height() * y)); };
        QTest::mousePress(window, Qt::LeftButton, {}, at(0.25, 0.25));
        QTest::mouseMove(window, at(0.5, 0.5));
        QTest::mouseMove(window, at(0.75, 0.75));
        QTest::mouseRelease(window, Qt::LeftButton, {}, at(0.75, 0.75));
        const QString target = qEnvironmentVariable("SCREENSHOTS");
        QTest::qWait(60);
        if (!target.isEmpty())
            window->grabWindow().save(QDir(target).filePath(u"cutting.png"_s));
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_VERIFY(world.find(u"attachedCount"_s));
        QTRY_VERIFY(!cover());
        const QQuickItem *files = world.find(u"composer"_s);
        const QString path = files->property("files").toList().value(0).toMap()[u"path"_s].toString();
        const QImage kept(path);
        QVERIFY(qAbs(kept.width() - 400) <= 3 && qAbs(kept.height() - 300) <= 3);
        QCOMPARE(kept.pixelColor(kept.rect().center()), QColor(Qt::green));
        QFile::remove(path);
        QCOMPARE(world.warnings, QStringList());
    }

    void thePartOfTheScreenIsDrawnOnto()
    {
        World world;
        QVERIFY(world.open());
        auto *grab = world.find(u"composer"_s)->findChild<QObject *>(u"screenCutter"_s)->property("grab").value<ScreenGrab *>();
        // Twice as fine as the display, as many are. The lines stand for something to be read.
        const QSize display = QGuiApplication::primaryScreen()->size();
        QImage screen(display * 2, QImage::Format_RGB32);
        screen.fill(Qt::white);
        for (int x = 0; x < screen.width(); x += 8)
            QPainter(&screen).fillRect(x, 0, 4, screen.height(), Qt::black);
        const auto cover = [] {
            for (QWindow *window : QGuiApplication::topLevelWindows()) {
                if (window->objectName() == u"cover" && window->isVisible())
                    return qobject_cast<QQuickWindow *>(window);
            }
            return static_cast<QQuickWindow *>(nullptr);
        };
        grab->show({screen}, {QGuiApplication::primaryScreen()});
        QTRY_VERIFY(cover());
        QQuickWindow *window = cover();
        QVERIFY(QTest::qWaitForWindowExposed(window));
        QTRY_COMPARE(window->size(), display);
        const auto drag = [&](QPoint from, QPoint to) {
            QTest::mousePress(window, Qt::LeftButton, {}, from);
            QTest::mouseMove(window, (from + to) / 2);
            QTest::mouseMove(window, to);
            QTest::mouseRelease(window, Qt::LeftButton, {}, to);
        };
        // What repeats is only among the items that are shown.
        const auto item = [&](const QString &name) {
            QList<QQuickItem *> items{window->contentItem()};
            for (qsizetype next = 0; next < items.size(); ++next) {
                if (items[next]->objectName() == name)
                    return items[next];
                items.append(items[next]->childItems());
            }
            return static_cast<QQuickItem *>(nullptr);
        };
        const auto click = [&](const QString &name) {
            QQuickItem *button = item(name);
            QVERIFY2(button && button->isVisible() && button->isEnabled(), qPrintable(name));
            QTest::mouseClick(window, Qt::LeftButton, {}, button->mapToScene({button->width() / 2, button->height() / 2}).toPoint());
        };
        QTest::qWait(50);
        drag({100, 100}, {500, 400});
        QTest::qWait(50);
        const auto *marks = qobject_cast<ShotMarks *>(item(u"marks"_s));
        QVERIFY(marks && !item(u"undoMark"_s)->isEnabled());
        click(u"mark frame"_s);
        drag({120, 120}, {220, 200});
        click(u"mark arrow"_s);
        drag({240, 120}, {340, 200});
        click(u"mark pen"_s);
        drag({360, 120}, {460, 200});
        click(u"mark cover"_s);
        drag({120, 220}, {300, 340});
        QCOMPARE(marks->count(), 4);
        drag({310, 220}, {490, 390});
        QTest::keyClick(window, Qt::Key_Z, Qt::ControlModifier);
        QCOMPARE(marks->count(), 4);
        // One that is just a click is not meant.
        drag({310, 220}, {310, 220});
        QCOMPARE(marks->count(), 4);
        click(u"mark write"_s);
        click(u"color #2f9e44"_s);
        QTest::mouseClick(window, Qt::LeftButton, {}, {330, 300});
        QTRY_VERIFY(item(u"letters"_s)->hasActiveFocus());
        for (const char letter : "Xem day")
            if (letter)
                QTest::keyClick(window, letter);
        QTest::keyClick(window, Qt::Key_Return);
        QCOMPARE(marks->count(), 5);
        const QString target = qEnvironmentVariable("SCREENSHOTS");
        QTest::qWait(60);
        if (!target.isEmpty())
            window->grabWindow().save(QDir(target).filePath(u"drawing.png"_s));
        click(u"acceptCut"_s);
        QTRY_VERIFY(world.find(u"attachedCount"_s));
        const QString path = world.find(u"composer"_s)->property("files").toList().value(0).toMap()[u"path"_s].toString();
        const QImage kept(path);
        QFile::remove(path);
        QVERIFY(qAbs(kept.width() - 800) <= 3 && qAbs(kept.height() - 600) <= 3);
        // From a place on the display to the pixel in what was kept.
        const auto at = [&](int x, int y) { return kept.pixelColor((x - 100) * 2, (y - 100) * 2); };
        const auto isRed = [](const QColor &color) { return color.red() > 180 && color.green() < 110 && color.blue() < 110; };
        QVERIFY(isRed(at(120, 160)) && isRed(at(170, 200)) && !isRed(at(170, 160)));
        QVERIFY(isRed(at(290, 160)) && isRed(at(410, 160)));
        for (int x = 130; x < 290; ++x)
            QVERIFY2(at(x, 280).red() > 60 && at(x, 280).red() < 200, "the lines can still be seen");
        QVERIFY(at(400, 380).red() < 20 || at(400, 380).red() > 235);
        int green = 0;
        for (int x = 330; x < 420; ++x)
            for (int y = 300; y < 325; ++y)
                green += at(x, y).green() > at(x, y).red() + 60;
        QVERIFY(green > 50);
        QCOMPARE(world.warnings, QStringList());
    }

    void textIsStyledWhileItIsWritten()
    {
        World world;
        QVERIFY(world.open());
        QQuickItem *input = world.find(u"input"_s);
        const auto styles = [&] {
            QVariantList list;
            QMetaObject::invokeMethod(world.find(u"composer"_s)->property("formatter").value<QObject *>(), "styles", Q_RETURN_ARG(QVariantList, list));
            QStringList words;
            for (const QVariant &entry : list) {
                const QVariantMap style = entry.toMap();
                words.append(u"%1+%2 %3"_s.arg(style[u"start"_s].toInt()).arg(style[u"length"_s].toInt()).arg(style[u"look"_s].toString()));
            }
            return words;
        };
        world.insert(u"một hai"_s);
        QCOMPARE(styles(), QStringList());
        QMetaObject::invokeMethod(input, "select", Q_ARG(int, 4), Q_ARG(int, 7));
        world.press(Qt::Key_B, Qt::ControlModifier);
        QCOMPARE(styles(), QStringList({u"4+3 b"_s}));
        QVERIFY(world.click(u"format"_s));
        QVERIFY(world.click(u"paint #db342e"_s));
        QCOMPARE(styles(), QStringList({u"4+3 b,c_db342e"_s}));
        // Written on at the end it goes on, and in front everything moves along.
        input->setProperty("cursorPosition", 7);
        world.insert(u" ba"_s);
        QCOMPARE(styles(), QStringList({u"4+6 b,c_db342e"_s}));
        input->setProperty("cursorPosition", 0);
        world.insert(u"  "_s);
        QCOMPARE(styles(), QStringList({u"6+6 b,c_db342e"_s}));
        // Chosen without letters, it is for the next ones.
        input->setProperty("cursorPosition", 2);
        world.press(Qt::Key_I, Qt::ControlModifier);
        world.insert(u"x"_s);
        QCOMPARE(styles(), QStringList({u"2+1 i"_s, u"7+6 b,c_db342e"_s}));
        world.press(Qt::Key_Backspace);
        QCOMPARE(styles(), QStringList({u"6+6 b,c_db342e"_s}));
        world.picture(u"format"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.newestBody(), u"một hai ba"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QCOMPARE(world.messages.index(0).data(MessageModel::StyledRole), u"một <b><font color=\"#db342e\">hai ba</font></b>"_s);
        QCOMPARE(styles(), QStringList());
        world.insert(u"thường"_s);
        QCOMPARE(styles(), QStringList());
        world.picture(u"formatted"_s);
        QCOMPARE(world.warnings, QStringList());
    }

    void aDocumentIsReadHere()
    {
        World world;
        QVERIFY(world.open());
        const QString path = world.ownFolder.filePath(u"Báo giá.pdf"_s);
        {
            QPdfWriter writer(path);
            writer.setPageSize(QPageSize(QPageSize::A5));
            QPainter painter(&writer);
            painter.setFont(QFont(u"Noto Sans"_s, 20));
            for (int page = 1; page <= 3; ++page) {
                if (page > 1)
                    writer.newPage();
                painter.drawText(QRect(0, 0, writer.width(), writer.height()), Qt::AlignLeft, u"Báo giá trang %1\nTổng cộng"_s.arg(page));
            }
        }
        world.messages.sendFiles({path}, {});
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QTest::qWait(300);
        const auto card = [&] {
            QQuickItem *item = nullptr;
            QMetaObject::invokeMethod(world.find(u"messageList"_s), "itemAtIndex", Q_RETURN_ARG(QQuickItem *, item), Q_ARG(int, 0));
            return item->mapToScene({item->width() - 190, item->height() / 2 - 10}).toPoint();
        };
        QTest::mouseClick(&world.view, Qt::LeftButton, {}, card());
        QTRY_VERIFY(world.find(u"pdfPages"_s));
        QTRY_COMPARE(world.find(u"pdfPages"_s)->property("count").toInt(), 3);
        QTRY_VERIFY(world.find(u"pdfPage 0"_s) && world.find(u"pdfPage 0"_s)->property("drawn").toBool());
        QVERIFY(!world.find(u"pdfTrouble"_s));
        world.picture(u"pdf"_s);

        const QQuickItem *page = world.find(u"pdfPage 0"_s);
        QTRY_VERIFY(world.find(u"letters"_s) && world.find(u"letters"_s)->isEnabled());
        QTest::mouseDClick(&world.view, Qt::LeftButton, {}, page->mapToScene({page->width() * 0.12, page->height() * 0.075}).toPoint());
        QTRY_VERIFY(world.find(u"pickedWords"_s));
        world.picture(u"pdf-marked"_s);
        QGuiApplication::clipboard()->clear();
        world.press(Qt::Key_C, Qt::ControlModifier);
        QVERIFY(!QGuiApplication::clipboard()->text().isEmpty());

        const QTemporaryDir downloads;
        Preferences::instance().setFolder(u"downloads"_s, QUrl::fromLocalFile(downloads.path()));
        QVERIFY(world.click(u"savePdfText"_s));
        QTRY_VERIFY(QFileInfo::exists(downloads.filePath(u"Báo giá.txt"_s)));
        QFile text(downloads.filePath(u"Báo giá.txt"_s));
        QVERIFY(text.open(QFile::ReadOnly));
        const QString all = QString::fromUtf8(text.readAll()).normalized(QString::NormalizationForm_C);
        QCOMPARE(all, u"Báo giá trang 1\nTổng cộng\n\nBáo giá trang 2\nTổng cộng\n\nBáo giá trang 3\nTổng cộng\n"_s);
        Preferences::instance().setProperty("downloads", QString());
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"pdfPages"_s));

        // The same from what the conversation shares.
        QVERIFY(world.click(u"showDetails"_s));
        const QString shared = u"shared "_s + QString::number(world.messages.index(0).data(MessageModel::LocalIdRole).toLongLong());
        QTRY_VERIFY(world.find(shared));
        QVERIFY(world.click(shared));
        QTRY_VERIFY(world.find(u"pdfPages"_s));
        QTRY_COMPARE(world.find(u"pdfPages"_s)->property("count").toInt(), 3);
        world.press(Qt::Key_Escape);
        QTRY_VERIFY(!world.find(u"pdfPages"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void manyMessagesAreTranslatedAtOnce()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY2(!world.find(u"translateAll"_s), "there is nothing foreign yet");
        constexpr int Count = 40;
        for (int n = 1; n <= Count; ++n)
            world.core->tellFakeServer(u"write"_s, u"Where should everybody meet, number %1?"_s.arg(n));
        QTRY_COMPARE(world.messages.rowCount(), Count + 1);
        world.messages.send(u"Nobody translates what we write"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QTRY_VERIFY(world.find(u"translateAll"_s));
        QTest::qWait(300);

        // In the middle, so that there is something newer than what can be seen.
        QMetaObject::invokeMethod(world.find(u"messageList"_s), "positionViewAtIndex", Q_ARG(int, 20), Q_ARG(int, 1));
        QTest::qWait(300);
        QVariant seen;
        QMetaObject::invokeMethod(world.find(u"messageList"_s), "onScreen", Q_RETURN_ARG(QVariant, seen));
        const QVariantList visible = seen.toList();
        QVERIFY(visible.size() > 3 && visible.size() < 30);
        QVariantList order;
        connect(&world.messages, &QAbstractItemModel::dataChanged, this, [&](const QModelIndex &row, const QModelIndex &, const QList<int> &roles) {
            if (roles == QList<int>{MessageModel::TranslatedRole})
                order.append(row.data(MessageModel::LocalIdRole));
        });
        QVERIFY(world.click(u"translateAll"_s));
        QTRY_COMPARE(world.messages.batch(), MessageModel::Translated);
        QCOMPARE(order.size(), Count);
        // Three are asked for together, so their answers may change places.
        for (qsizetype n = 0; n < visible.size(); ++n)
            QVERIFY(std::abs(order.indexOf(visible[n]) - n) < 3);
        QCOMPARE(world.messages.index(0).data(MessageModel::TranslatedRole).toString(), QString());
        QVERIFY(!world.messages.index(1).data(MessageModel::TranslatedRole).toString().isEmpty());
        world.picture(u"translated-all"_s);

        QVERIFY(world.click(u"translateAll"_s));
        QTRY_COMPARE(world.messages.batch(), MessageModel::Offered);
        QCOMPARE(world.messages.index(1).data(MessageModel::TranslatedRole).toString(), QString());

        // When the service has had enough, nothing more is asked for, and that is said once.
        for (int n = 1; n <= 5; ++n)
            world.core->tellFakeServer(u"write"_s, u"Overload everything, number %1"_s.arg(n));
        QTRY_COMPARE(world.messages.rowCount(), Count + 7);
        QSignalSpy failures(&world.messages, &MessageModel::actionFailed);
        order.clear();
        world.messages.translateAll({});
        QTRY_COMPARE(world.messages.batch(), MessageModel::Offered);
        QCOMPARE(failures.count(), 1);
        QCOMPARE(failures[0][0].toInt(), int(MessageModel::TranslatingAll));
        QVERIFY(order.isEmpty());
        QCOMPARE(world.warnings, QStringList());
    }

    void aMessageIsTranslated()
    {
        World world;
        QVERIFY(world.open());
        const auto openMenu = [&] {
            QQuickItem *item = nullptr;
            QMetaObject::invokeMethod(world.find(u"messageList"_s), "itemAtIndex", Q_RETURN_ARG(QQuickItem *, item), Q_ARG(int, 0));
            world.clickOn(item, Qt::RightButton);
        };
        // What is written in the language of the interface needs none.
        openMenu();
        QTRY_VERIFY(world.find(u"menu copy"_s));
        QVERIFY(!world.find(u"menu translate"_s));
        world.press(Qt::Key_Escape);
        world.core->tellFakeServer(u"write"_s, u"See you at nine?"_s);
        QTRY_COMPARE(world.newestBody(), u"See you at nine?"_s);
        QTest::qWait(200);
        openMenu();
        QVERIFY(world.click(u"menu translate"_s));
        QTRY_COMPARE(world.text(u"translated"_s), u"vi: See you at nine?"_s);
        world.picture(u"translated"_s);
        openMenu();
        QVERIFY(world.click(u"menu translate"_s));
        QTRY_VERIFY(!world.find(u"translated"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void movingPicturesAreFoundAndSent()
    {
        World world;
        QVERIFY(world.open());
        QTemporaryDir folder;
        for (int n = 0; n < 6; ++n) {
            QImage still(64, 48, QImage::Format_RGB32);
            still.fill(QColor::fromHsv(n * 55, 150, 200));
            const QString file = folder.filePath(QString::number(n) + u".png"_s);
            QVERIFY(still.save(file));
            world.core->tellFakeServer(u"offer file"_s, u"still%1:%2"_s.arg(n).arg(file));
            world.core->tellFakeServer(u"offer file"_s, u"gif%1:%2"_s.arg(n).arg(QStringLiteral(TEST_DATA "/moving.gif")));
        }
        QVERIFY(world.click(u"chooseSticker"_s));
        QVERIFY(world.click(u"tab-gifs"_s));
        // The next ones come by themselves, because there is room.
        QTRY_COMPARE(world.find(u"gifs"_s)->property("count").toInt(), 6);
        QTest::qWait(300);
        world.picture(u"gifs"_s);
        // What people look for is a click away, and another one leads back.
        QTRY_COMPARE(world.find(u"gifTopics"_s)->property("count").toInt(), 2);
        QVERIFY(world.click(u"gifTopic 1"_s));
        QCOMPARE(world.find(u"gifSearch"_s)->property("text").toString(), u"nothing"_s);
        QTRY_COMPARE(world.find(u"gifs"_s)->property("count").toInt(), 0);
        QVERIFY(world.click(u"gifTopic 1"_s));
        QTRY_COMPARE(world.find(u"gifs"_s)->property("count").toInt(), 6);
        world.find(u"gifSearch"_s)->forceActiveFocus();
        world.insert(u"nothing"_s);
        QMetaObject::invokeMethod(world.find(u"gifSearch"_s), "textEdited");
        QTRY_COMPARE(world.find(u"gifs"_s)->property("count").toInt(), 0);
        world.find(u"gifSearch"_s)->setProperty("text", QString());
        QMetaObject::invokeMethod(world.find(u"gifSearch"_s), "textEdited");
        QTRY_VERIFY(world.find(u"gif 0"_s));
        QVERIFY(world.click(u"gif 1"_s));
        QTRY_COMPARE(world.messages.rowCount(), 2);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QCOMPARE(world.messages.index(0).data(MessageModel::KindRole).toInt(), int(MessageKind::Gif));
        QTRY_VERIFY(!world.find(u"stickerPanel"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void severalMessagesAreChosen()
    {
        World world;
        QVERIFY(world.open());
        const int before = world.messages.rowCount();
        world.find(u"input"_s)->forceActiveFocus();
        for (const QString &text : {u"một"_s, u"hai"_s, u"ba"_s}) {
            world.insert(text);
            world.press(Qt::Key_Return);
            QTRY_COMPARE(world.newestBody(), text);
            QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        }
        world.insert(u"dở"_s);
        const auto row = [&](int n) {
            QQuickItem *item = nullptr;
            QMetaObject::invokeMethod(world.find(u"messageList"_s), "itemAtIndex", Q_RETURN_ARG(QQuickItem *, item), Q_ARG(int, n));
            return item;
        };
        const auto tap = [&](int n) { world.clickOn(row(n), Qt::LeftButton); };
        world.clickOn(row(0), Qt::RightButton);
        QVERIFY(world.click(u"menu several"_s));
        QTRY_COMPARE(world.text(u"chosenCount"_s), u"Đã chọn 1 tin"_s);
        tap(1);
        QTRY_COMPARE(world.text(u"chosenCount"_s), u"Đã chọn 2 tin"_s);
        QVERIFY(world.find(u"sure recallAll"_s)->isEnabled());
        // What somebody else wrote cannot be taken back. The others can.
        tap(3);
        QTRY_COMPARE(world.text(u"chosenCount"_s), u"Đã chọn 3 tin"_s);
        QVERIFY(world.click(u"sure recallAll"_s));
        QTRY_COMPARE(world.text(u"yes recallAll"_s), u"Thu hồi 2 tin"_s);
        world.picture(u"choosing"_s);
        tap(3);
        QTRY_COMPARE(world.text(u"chosenCount"_s), u"Đã chọn 2 tin"_s);
        QVERIFY(world.click(u"copyAll"_s));
        QTRY_VERIFY(!world.find(u"choosingBar"_s));
        QCOMPARE(QGuiApplication::clipboard()->text(), u"hai\nba"_s);
        QCOMPARE(world.text(u"input"_s), u"dở"_s);

        world.clickOn(row(0), Qt::RightButton);
        QVERIFY(world.click(u"menu several"_s));
        tap(1);
        QVERIFY(world.click(u"sure recallAll"_s));
        QVERIFY(world.click(u"yes recallAll"_s));
        QTRY_VERIFY(world.messages.index(0).data(MessageModel::RecalledRole).toBool() && world.messages.index(1).data(MessageModel::RecalledRole).toBool());
        QVERIFY(!world.messages.index(2).data(MessageModel::RecalledRole).toBool());

        // The menu of a single message has no place here: it would act on that one alone.
        world.clickOn(row(2), Qt::RightButton);
        QVERIFY(world.click(u"menu several"_s));
        QTRY_COMPARE(world.text(u"chosenCount"_s), u"Đã chọn 1 tin"_s);
        world.clickOn(row(0), Qt::RightButton);
        QTRY_COMPARE(world.text(u"chosenCount"_s), u"Đã chọn 2 tin"_s);
        QVERIFY(!world.find(u"menu recall"_s) && !world.find(u"menu several"_s));
        // One of them is recalled already. That keeps nobody from recalling the other.
        QVERIFY(world.click(u"sure recallAll"_s));
        QTRY_COMPARE(world.text(u"yes recallAll"_s), u"Thu hồi 1 tin"_s);
        QVERIFY(world.click(u"yes recallAll"_s));
        QTRY_VERIFY(world.messages.index(2).data(MessageModel::RecalledRole).toBool());
        QTRY_VERIFY(!world.find(u"choosingBar"_s));

        world.clickOn(row(2), Qt::RightButton);
        QVERIFY(world.click(u"menu several"_s));
        tap(0);
        QTRY_VERIFY(!world.find(u"sure recallAll"_s)->isEnabled());
        QVERIFY(world.click(u"hideAll"_s));
        QVERIFY(world.click(u"confirmHide"_s));
        QTRY_COMPARE(world.messages.rowCount(), before + 1);
        QTRY_VERIFY(!world.find(u"choosingBar"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aLinkIsShownBeforeItIsSent()
    {
        World world;
        QTemporaryDir folder;
        QImage drawing(64, 64, QImage::Format_RGB32);
        drawing.fill(QColor(u"#3a86ff"_s));
        QVERIFY(drawing.save(folder.filePath(u"preview.png"_s)));
        world.core->tellFakeServer(u"offer file"_s, u"preview:"_s + folder.filePath(u"preview.png"_s));
        QVERIFY(world.open());
        world.find(u"input"_s)->forceActiveFocus();
        world.insert(u"xem https://example.com/news nhé"_s);
        QTRY_COMPARE(world.text(u"linkTitle"_s), u"A page"_s);
        QCOMPARE(world.text(u"linkDetail"_s), u"example.com · What it is about"_s);
        QTest::qWait(300);
        world.picture(u"link-preview"_s);
        world.press(Qt::Key_Return);
        QTRY_VERIFY(!world.find(u"linkTitle"_s));
        QTRY_COMPARE(world.newestBody(), u"xem https://example.com/news nhé"_s);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        QCOMPARE(world.messages.index(0).data(MessageModel::KindRole).toInt(), int(MessageKind::Link));
        world.picture(u"link-sent"_s);

        // Without it, the same words are only a text.
        world.insert(u"https://example.com/news"_s);
        QVERIFY(world.click(u"dismissLink"_s));
        QTRY_VERIFY(!world.find(u"linkTitle"_s));
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.newestBody(), u"https://example.com/news"_s);
        QCOMPARE(world.messages.index(0).data(MessageModel::KindRole).toInt(), int(MessageKind::Text));

        Preferences::instance().setProperty("previewLinks", false);
        world.insert(u"https://example.com/other"_s);
        QTest::qWait(1200);
        QVERIFY(!world.find(u"linkTitle"_s));
        Preferences::instance().setProperty("previewLinks", true);
        QCOMPARE(world.warnings, QStringList());
    }

    void aConversationIsEncrypted()
    {
        World world;
        QVERIFY(world.open());
        QVERIFY2(!world.find(u"encrypt"_s), "not offered before it was tried enough");
        Preferences::instance().setProperty("encryption", true);
        QVERIFY(world.click(u"encrypt"_s));
        world.picture(u"encrypt-question"_s);
        QVERIFY(world.click(u"encryptNow"_s));
        QTRY_COMPARE(world.text(u"toast"_s), u"Không bật được mã hóa. Người kia có thể chưa có thiết bị hỗ trợ."_s);
        QVERIFY(!world.messages.encrypted());
        world.core->tellFakeServer(u"keys"_s, world.messages.conversationKey().sliced(2));
        QVERIFY(world.click(u"encrypt"_s));
        QVERIFY(world.click(u"encryptNow"_s));
        QTRY_VERIFY(world.messages.encrypted());
        QVERIFY(world.find(u"chooseFiles"_s) && world.find(u"chooseSticker"_s));
        QVERIFY(world.find(u"record"_s));
        world.find(u"input"_s)->forceActiveFocus();
        world.insert(u"chỉ hai ta"_s);
        world.press(Qt::Key_Return);
        QTRY_COMPARE(world.newestState(), int(MessageRow::Sent));
        world.picture(u"encrypted"_s);
        // What both can compare.
        QVERIFY(!world.find(u"doubtStrip"_s));
        QVERIFY(world.click(u"encrypt"_s));
        QTRY_COMPARE(world.messages.safetyCode().size(), 60);
        QTest::qWait(250);
        world.picture(u"safety-code"_s);
        QVERIFY(world.click(u"closeCode"_s));
        QTRY_VERIFY(!world.find(u"closeCode"_s));
        // Other keys are not taken without a word.
        world.core->tellFakeServer(u"keys"_s, world.messages.conversationKey().sliced(2));
        world.core->encrypt(world.messages.account(), world.messages.conversationKey());
        QTRY_VERIFY(world.find(u"doubtStrip"_s));
        world.picture(u"keys-changed"_s);
        QVERIFY(world.click(u"trustKeys"_s));
        QTRY_VERIFY(!world.find(u"doubtStrip"_s));
        // It stays on, whatever is chosen later.
        Preferences::instance().setProperty("encryption", false);
        QVERIFY(world.find(u"encrypt"_s));
        QCOMPARE(world.warnings, QStringList());
    }

    void aCodeKeepsOthersOut()
    {
        QTemporaryDir folder;
        {
            World world(folder.path());
            QTRY_VERIFY(world.appLock.known());
            QVERIFY(!world.appLock.locked());
            QVERIFY(world.open());
            QVERIFY(world.click(u"section-settings"_s));
            QVERIFY(world.click(u"page privacy"_s));
            QVERIFY(world.click(u"setPasscode"_s));
            QTRY_COMPARE(world.view.focusObject(), world.find(u"newPasscode"_s));
            world.insert(u"123"_s);
            QVERIFY(world.click(u"samePasscode"_s));
            world.insert(u"123"_s);
            QVERIFY(!world.find(u"savePasscode"_s)->isEnabled());
            world.find(u"newPasscode"_s)->setProperty("text", u"mèo 12"_s);
            world.find(u"samePasscode"_s)->setProperty("text", u"mèo 12"_s);
            world.picture(u"passcode-set"_s);
            QVERIFY(world.click(u"savePasscode"_s));
            QTRY_VERIFY(world.appLock.enabled());
            QTRY_VERIFY(!world.find(u"savePasscode"_s));
            world.picture(u"settings-lock"_s);

            world.press(Qt::Key_L, Qt::ControlModifier);
            QTRY_VERIFY(world.find(u"passcode"_s));
            QVERIFY(!world.find(u"messageList"_s) && !world.find(u"conversations"_s));
            QVERIFY(!world.messages.reading());
            world.picture(u"locked"_s);
            world.insert(u"sai rồi"_s);
            world.press(Qt::Key_Return);
            QTRY_COMPARE(world.text(u"lockProblem"_s), u"Mã không đúng."_s);
            QVERIFY(world.appLock.locked());
            world.insert(u"mèo 12"_s);
            world.press(Qt::Key_Return);
            QTRY_VERIFY(!world.appLock.locked());
            QTRY_VERIFY(world.find(u"section-settings"_s));
            QCOMPARE(world.warnings, QStringList());
        }
        {
            // Also after a start.
            World world(folder.path());
            QTRY_VERIFY(world.appLock.known());
            QVERIFY(world.appLock.locked() && !world.find(u"conversations"_s));
            // Guessing gets slow.
            for (int n = 0; n < 5; ++n) {
                QTRY_VERIFY(!world.appLock.busy());
                world.appLock.unlock(u"0000"_s);
            }
            QTRY_VERIFY(world.appLock.wait() > 20);
            QTRY_VERIFY(!world.find(u"passcode"_s)->isEnabled());
            QVERIFY(world.click(u"forgotPasscode"_s));
            QVERIFY(world.click(u"deleteEverything"_s));
            QTRY_VERIFY(!world.appLock.locked() && !world.appLock.enabled());
            QTRY_COMPARE(world.accounts.current(), QString());
            QTRY_VERIFY(world.find(u"code"_s));
            QCOMPARE(world.warnings, QStringList());
        }
    }

    void theLanguageCanBeChangedAtAnyTime()
    {
        World world;
        QTRY_VERIFY(world.find(u"language"_s));
        world.picture(u"login-languages"_s);
        QVERIFY(world.click(u"language"_s));
        QVERIFY(world.click(u"menu language en"_s));
        QTRY_COMPARE(world.text(u"language"_s), u"English"_s);
        world.picture(u"login-english"_s);
        QVERIFY(world.open());
        world.picture(u"chat-english"_s);
        QVERIFY(world.click(u"section-settings"_s));
        QVERIFY(world.click(u"page looks"_s));
        QTRY_COMPARE(world.text(u"openLanguages"_s), u"Open the folder"_s);
        world.picture(u"settings-english"_s);
        QVERIFY(world.click(u"language"_s));
        QVERIFY(world.click(u"menu language vi"_s));
        QTRY_COMPARE(world.text(u"openLanguages"_s), u"Mở thư mục"_s);
        QCOMPARE(world.text(u"language"_s), u"Tiếng Việt"_s);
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
