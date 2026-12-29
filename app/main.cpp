#include "AccountController.h"
#include "AppIcon.h"
#include "AppLock.h"
#include "CallController.h"
#include "AutoStart.h"
#include "Bench.h"
#include "ContactModel.h"
#include "CrashNotes.h"
#include "ConversationModel.h"
#include "FaceSheet.h"
#include "FramePacing.h"
#include "Front.h"
#include "Language.h"
#include "LoginController.h"
#include "MessageModel.h"
#include "Notifier.h"
#include "PictureProvider.h"
#include "Preferences.h"
#include "RegisterTypes.h"
#include "Steps.h"
#include "Support.h"
#include "Tray.h"
#include "Updater.h"

#include <QCommandLineParser>
#include <QDir>
#include <QGuiApplication>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QCursor>
#include <QScreen>
#include <QStandardPaths>
#include <QTimer>

#include <memory>

using namespace Qt::StringLiterals;

// Says why the application cannot start.
static int showNotice(QGuiApplication &app, const QString &message, const QString &theme)
{
    QQmlApplicationEngine engine;
    engine.setInitialProperties({{u"message"_s, message}, {u"theme"_s, theme}});
    engine.loadFromModule("App", "Notice");
    app.exec();
    return 1;
}

// What another start of the application says to the running one. Without a word it only wants it to be seen.
static const QByteArray QUIT = "quit";

static QtMessageHandler usual;

// Trouble in the interface goes into the log as well.
static void hearMessage(QtMsgType type, const QMessageLogContext &context, const QString &message)
{
    if (type == QtWarningMsg || type == QtCriticalMsg) {
        if (const QString trouble = Support::trouble(message); !trouble.isEmpty())
            CoreClient::noteTrouble(trouble);
    }
    if (usual)
        usual(type, context, message);
}

// Accounts with their keys first, then whatever else is in the folder.
static int eraseEverything(QGuiApplication &app, const QString &folder, std::unique_ptr<QLockFile> lock)
{
    if (const std::unique_ptr<CoreClient> core = CoreClient::open(folder)) {
        const quint64 request = core->forgetPasscode();
        QObject::connect(core.get(), &CoreClient::commandDone, &app, [&](quint64 done, int errorCode) {
            if (done == request)
                app.exit(errorCode ? 1 : 0);
        });
        QTimer::singleShot(30'000, &app, [&] { app.exit(1); });
        if (const int failed = app.exec())
            return failed;
    }
    lock.reset(); // It is in there as well.
    return QDir(folder).removeRecursively() ? 0 : 1;
}

int main(int argc, char *argv[])
{
    followDisplayRefreshRate();
    QGuiApplication app(argc, argv);
    QQuickStyle::setStyle(u"Basic"_s);
    qml_register_types_App();
    useCompiledInterface();
    app.setApplicationName(QStringLiteral(APP_ID));
    app.setApplicationDisplayName(QStringLiteral(APP_NAME));
    app.setApplicationVersion(QStringLiteral(APP_VERSION));
    app.setWindowIcon(appIcon());

    QCommandLineParser parser;
    parser.addHelpOption();
    parser.addVersionOption();
    const QCommandLineOption demo(u"demo"_s, u"Use made-up data: how many conversations, how many messages in each."_s,
                                  u"conversations,messages"_s, u"200,2000"_s);
    const QCommandLineOption data(u"data"_s, u"Keep the data in another folder."_s, u"folder"_s);
    const QCommandLineOption open(u"open"_s, u"Begin with a conversation."_s, u"key"_s);
    const QCommandLineOption screenshot(u"screenshot"_s, u"Save a picture of the window and quit."_s, u"file"_s);
    const QCommandLineOption theme(u"theme"_s, u"Look: light, dark, or else as the system."_s, u"name"_s);
    const QCommandLineOption bench(u"bench"_s, u"Measure the performance, write it down and quit."_s, u"file"_s);
    const QCommandLineOption screen(u"screen"_s, u"Open on this display, counted from 1."_s, u"number"_s);
    const QCommandLineOption hidden(u"hidden"_s, u"Begin in the system tray."_s);
    const QCommandLineOption quit(u"quit"_s, u"End the running application."_s);
    const QCommandLineOption erase(u"erase"_s, u"Delete everything on this computer: accounts, messages and settings."_s);
    parser.addOptions({demo, data, open, screenshot, theme, bench, screen, hidden, quit, erase});
    parser.process(app);

    std::unique_ptr<CoreClient> core;
    std::unique_ptr<QLockFile> lock;
    QString settings;
    std::unique_ptr<Steps> steps; // Not for made-up data.
    QLocalServer callers; // Whoever starts the application again finds the running one here.
    const auto keepChoices = [](const QString &file) {
        Preferences::instance().keepIn(file);
        if (Preferences::instance().frameRate() < 0)
            drawWithoutLimit();
    };
    if (parser.isSet(demo) || parser.isSet(bench)) {
        if (parser.isSet(data))
            keepChoices(QDir(parser.value(data)).filePath(u"interface.ini"_s));
        const QStringList sizes = parser.value(demo).split(u',');
        core = CoreClient::demo(sizes.value(0).toInt(), sizes.value(1).toInt());
    } else {
        // Whoever makes a folder `data` beside the program keeps everything there, such as on another drive.
        const QDir beside(QDir(app.applicationDirPath()).filePath(u"data"_s));
        const QString folder = parser.isSet(data) ? parser.value(data)
            : beside.exists()                     ? beside.path()
                                                  : QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
        if (!QDir().mkpath(folder))
            return showNotice(app, words(u"start.noFolder"_s, {{u"folder"_s, QDir::toNativeSeparators(folder)}}), parser.value(theme));
        settings = QDir(folder).filePath(u"interface.ini"_s);
        keepChoices(settings);
        Support::setLog(QDir(folder).filePath(u"log.txt"_s));
        Language::instance().lookIn(QDir(folder).filePath(u"languages"_s));
        lock = std::make_unique<QLockFile>(QDir(folder).filePath(u"running.lock"_s));
        lock->setStaleLockTime(0); // Only a crash leaves one behind, and then its process is gone.
        const QString address = QStringLiteral(APP_ID) + QString::number(qHash(QDir(folder).canonicalPath()), 16);
        const bool leaves = parser.isSet(quit) || parser.isSet(erase);
        if (!lock->tryLock()) {
            QLocalSocket running;
            running.connectToServer(address);
            if (running.waitForConnected(2000)) {
                if (!leaves)
                    return 0; // It comes to the front.
                running.write(QUIT);
                running.waitForBytesWritten(2000);
                running.disconnectFromServer();
            }
            if (!leaves)
                return showNotice(app, words(u"start.running"_s), parser.value(theme));
            if (!lock->tryLock(15'000))
                return 1;
        }
        if (parser.isSet(erase))
            return eraseEverything(app, folder, std::move(lock));
        if (leaves)
            return 0;
        QLocalServer::removeServer(address);
        callers.setSocketOptions(QLocalServer::UserAccessOption);
        callers.listen(address);
        const auto inFolder = [&](const QString &name) { return QDir(folder).filePath(name); };
        // When the run before this one began is all that is kept in this file.
        QFile began(inFolder(u"started.txt"_s));
        const QDateTime before = QFileInfo(began).lastModified();
        if (began.open(QFile::WriteOnly))
            began.write(QByteArray::number(QDateTime::currentSecsSinceEpoch()) + '\n');
        Support::setCrash(inFolder(u"crash.txt"_s), takeCrashNotes(inFolder(u"crash.new.txt"_s), inFolder(u"crash.txt"_s), before, inFolder(u"steps.txt"_s)));
        keepCrashNotes(inFolder(u"crash.new.txt"_s), app.applicationVersion());
        steps = std::make_unique<Steps>(inFolder(u"steps.txt"_s));
        core = CoreClient::open(folder);
        usual = qInstallMessageHandler(hearMessage);
    }
    if (!core)
        return showNotice(app, words(u"start.unreadable"_s), parser.value(theme));

    AccountController accounts(core.get(), settings);
    AppLock appLock(core.get());
    LoginController login(core.get());
    ContactModel contacts(core.get());
    ConversationModel conversations(core.get());
    MessageModel messages(core.get());
    const auto showCurrent = [&] {
        Preferences::instance().useAccount(accounts.current());
        contacts.setAccount(accounts.current());
        conversations.setAccount(accounts.current());
        messages.setAccount(accounts.current());
    };
    QObject::connect(&accounts, &AccountController::currentChanged, &accounts, showCurrent);
    showCurrent();
    FaceSheet::instance().follow(core.get(), &accounts);
    if (steps) {
        QObject::connect(&accounts, &AccountController::currentChanged, steps.get(), [&] { steps->add(accounts.current().isEmpty() ? u"no account"_s : u"another account"_s); });
        QObject::connect(&messages, &MessageModel::conversationKeyChanged, steps.get(), [&] {
            const QString key = messages.conversationKey();
            steps->add(key.isEmpty() ? u"no conversation"_s : key.startsWith(u"g:") ? u"a group"_s : u"a person"_s);
        });
    }
    messages.setConversationKey(parser.value(open));

    // Measurements and pictures leave the rest of the desktop alone.
    const bool passive = parser.isSet(bench) || parser.isSet(screenshot);
    Preferences &choices = Preferences::instance();
    std::unique_ptr<QQmlApplicationEngine> engine;
    std::unique_ptr<Tray> tray = passive ? nullptr : std::make_unique<Tray>();
    paceWindows([&choices] { return choices.frameRate(); });
    const auto window = [&] {
        return engine ? qobject_cast<QQuickWindow *>(engine->rootObjects().value(0)) : nullptr;
    };
    // The interface exists only while it is seen. Out of sight, only the engine goes on.
    CallController call(core.get());
    std::unique_ptr<QQmlApplicationEngine> callEngine;
    const auto tellCore = [&] {
        core->chooseDevice(DeviceRow::Microphone, choices.microphone());
        core->chooseDevice(DeviceRow::Loudspeaker, choices.loudspeaker());
        core->chooseDevice(DeviceRow::Camera, choices.camera());
        core->allowOpenH264(choices.openH264());
        core->takeGroupCalls(choices.groupCalls());
        core->limitPictures(choices.pictureRoom());
        core->limitLog(choices.logDays(), choices.logSize());
    };
    qsizetype told = 0;
    const auto tellOfAccounts = [&] {
        const QVariantList all = accounts.all();
        told = all.size();
        for (const QVariant &entry : all) {
            const QString account = entry.toMap()[u"account"_s].toString();
            core->takeCalls(account, choices.choiceOf(account, "takeCalls").toBool());
            core->fetchAhead(account, choices.choiceOf(account, "fetchAhead").toBool());
        }
    };
    QObject::connect(&choices, &Preferences::changed, &app, tellCore);
    QObject::connect(&choices, &Preferences::changed, &app, tellOfAccounts);
    // With every message as well, which changes nothing here.
    QObject::connect(&accounts, &AccountController::allChanged, &app, [&] {
        if (accounts.all().size() != told)
            tellOfAccounts();
    });
    tellCore();
    tellOfAccounts();
    const auto showCall = [&] {
        if (!call.active()) {
            // Not from inside a signal of the window itself.
            return QTimer::singleShot(0, &app, [&] {
                if (!call.active())
                    callEngine.reset();
            });
        }
        call.setDiscreet(!appLock.known() || appLock.locked() || (call.incoming() && !choices.choiceOf(call.account(), "notifyContent").toBool()));
        if (callEngine)
            return;
        callEngine = std::make_unique<QQmlApplicationEngine>();
        callEngine->addImageProvider(u"media"_s, new PictureProvider(core.get()));
        // Where somebody is looking: at our window, or else where they point.
        const QScreen *seen = window() ? window()->screen() : app.screenAt(QCursor::pos());
        const QRect room = (seen ? seen : app.primaryScreen())->availableGeometry();
        callEngine->setInitialProperties({{u"call"_s, QVariant::fromValue(&call)}, {u"theme"_s, parser.value(theme)}, {u"room"_s, QRectF(room)}});
        callEngine->loadFromModule("App", "CallWindow");
    };
    QObject::connect(&call, &CallController::changed, &app, showCall);

    // How the last window was when it went away, so that the next one is the same.
    struct
    {
        QRect frame;
        bool maximized = false;
        bool isKnown = false;
    } place;
    const auto show = [&] {
        if (QQuickWindow *shown = window()) {
            bringToFront(shown);
            return true;
        }
        if (steps)
            steps->add(u"the window opens"_s);
        engine = std::make_unique<QQmlApplicationEngine>();
        engine->addImageProvider(u"media"_s, new PictureProvider(core.get()));
        engine->setInitialProperties({{u"appLock"_s, QVariant::fromValue(&appLock)},
                                     {u"accounts"_s, QVariant::fromValue(&accounts)},
                                     {u"login"_s, QVariant::fromValue(&login)},
                                     {u"contacts"_s, QVariant::fromValue(&contacts)},
                                     {u"conversations"_s, QVariant::fromValue(&conversations)},
                                     {u"messages"_s, QVariant::fromValue(&messages)},
                                     {u"call"_s, QVariant::fromValue(&call)},
                                     {u"theme"_s, parser.value(theme)},
                                     {u"passive"_s, passive}});
        engine->loadFromModule("App", "Main");
        QQuickWindow *created = window();
        if (!created)
            return false;
        if (QScreen *target = app.screens().value(parser.value(screen).toInt() - 1)) {
            created->setScreen(target);
            QRect frame = created->geometry();
            frame.moveCenter(target->availableGeometry().center());
            created->setGeometry(frame);
        }
        if (place.isKnown) {
            // The display that it was on may be gone.
            if (app.screenAt(place.frame.center()))
                created->setGeometry(place.frame);
            if (place.maximized)
                created->showMaximized();
            bringToFront(created);
        }
        QObject::connect(created, &QQuickWindow::windowStateChanged, &app, [&, created](Qt::WindowState state) {
            if (state != Qt::WindowMinimized)
                place.maximized = state == Qt::WindowMaximized;
        });
        QObject::connect(created, &QQuickWindow::visibleChanged, &app, [&, created](bool visible) {
            if (visible || !tray)
                return;
            place.isKnown = true;
            if (!place.maximized || place.frame.isNull())
                place.frame = created->geometry();
            if (!choices.stayInTray() || !tray->available())
                return app.quit();
            appLock.lock();
            // Not from inside the window's own signal.
            QTimer::singleShot(0, &app, [&] { engine.reset(); });
        });
        return true;
    };

    if (tray) {
        app.setQuitOnLastWindowClosed(false);
        QObject::connect(tray.get(), &Tray::openChosen, &app, show);
        QObject::connect(tray.get(), &Tray::quitChosen, &app, &QCoreApplication::quit);
        QObject::connect(&callers, &QLocalServer::newConnection, &app, [&] {
            QLocalSocket *caller = callers.nextPendingConnection();
            QObject::connect(caller, &QLocalSocket::disconnected, &app, [&, caller] {
                const bool leave = caller->readAll() == QUIT;
                caller->deleteLater();
                if (leave)
                    app.quit();
                else
                    show();
            });
        });
        setAutoStart(choices.startWithSystem());
    }
    QObject::connect(&choices, &Preferences::changed, &app, [&, starts = choices.startWithSystem()]() mutable {
        if (tray && starts != choices.startWithSystem())
            setAutoStart(starts = choices.startWithSystem());
    });

    Notifier notifier(core.get());
    QString newsAccount, newsKey;
    const auto updateSight = [&] {
        notifier.setInSight(accounts.current(), messages.reading() ? messages.conversationKey() : QString());
    };
    QObject::connect(&messages, &MessageModel::readingChanged, &notifier, updateSight);
    QObject::connect(&messages, &MessageModel::conversationKeyChanged, &notifier, updateSight);
    if (tray) {
        QObject::connect(&notifier, &Notifier::unreadChanged, tray.get(), [&] { tray->setUnread(notifier.unread()); });
        QObject::connect(&Language::instance(), &Language::changed, tray.get(), [&] { tray->setUnread(notifier.unread()); });
        QObject::connect(&notifier, &Notifier::arrived, tray.get(),
                         [&](const QString &account, const QString &key, const QString &title, const QString &text, int others, const QImage &face) {
                             newsAccount = account;
                             newsKey = key;
                             if (!choices.choiceOf(account, "notify").toBool())
                                 return;
                             const QString more = others > 0 ? u'\n' + words(u"news.more"_s, {{u"count"_s, others}}) : QString();
                             if (choices.choiceOf(account, "notifyContent").toBool() && appLock.known() && !appLock.locked())
                                 tray->notify(title.isEmpty() ? app.applicationDisplayName() : title, text + more, face);
                             else
                                 tray->notify(app.applicationDisplayName(), words(u"news.hidden"_s));
                         });
        QObject::connect(tray.get(), &Tray::notificationChosen, &app, [&] {
            accounts.setCurrent(newsAccount);
            messages.setConversationKey(newsKey);
            show();
        });
    }

    if (!parser.isSet(demo) && !passive) {
        // Only what the installer has put there can be replaced by the next one.
        const QDir place(app.applicationDirPath());
#if defined(Q_OS_WIN)
        const QString ending = place.exists(u"uninstall.exe"_s) ? u"-windows-x86_64-setup.exe"_s : QString();
#else
        const QString ending;
#endif
        const QString downloads = QStandardPaths::writableLocation(QStandardPaths::TempLocation) + u'/' + app.applicationName() + u"-update"_s;
        Updater &updater = Updater::instance();
        updater.start(core.get(), app.applicationVersion(), ending, downloads, place);
        // Long after this block, so nothing of it can be used there.
        QObject::connect(&updater, &Updater::ready, &app, [](const QString &installer, const QStringList &arguments) {
            if (Updater::run(installer, arguments))
                QCoreApplication::quit();
            else
                Updater::instance().refused();
        });
        updater.keepLooking();
    }

    const bool startHidden = parser.isSet(hidden) && tray && tray->available() && !accounts.current().isEmpty();
    if (!startHidden && !show())
        return 1;
    if (parser.isSet(screenshot)) {
        QTimer::singleShot(1500, &app, [&] {
            app.exit(window()->grabWindow().save(parser.value(screenshot)) ? 0 : 1);
        });
    }
    if (parser.isSet(bench)) {
        app.setQuitOnLastWindowClosed(false);
        startBench(window(), conversations, messages, parser.value(bench), [&engine] { engine.reset(); });
    }
    const int result = app.exec();
    engine.reset();
    return result;
}
