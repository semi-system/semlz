#include "AccountController.h"
#include "AppIcon.h"
#include "AutoStart.h"
#include "Bench.h"
#include "ContactModel.h"
#include "ConversationModel.h"
#include "FramePacing.h"
#include "LoginController.h"
#include "MessageModel.h"
#include "Notifier.h"
#include "PictureProvider.h"
#include "Preferences.h"
#include "RegisterTypes.h"
#include "Tray.h"

#include <QCommandLineParser>
#include <QDir>
#include <QGuiApplication>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QScreen>
#include <QStandardPaths>
#include <QTimer>

#include <atomic>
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

int main(int argc, char *argv[])
{
    followDisplayRefreshRate();
    QGuiApplication app(argc, argv);
    QQuickStyle::setStyle(u"Basic"_s);
    qml_register_types_App();
    app.setApplicationName(QStringLiteral(APP_ID));
    app.setApplicationDisplayName(QStringLiteral(APP_NAME));
    app.setApplicationVersion(QStringLiteral(APP_VERSION));
    app.setWindowIcon(appIcon());

    QCommandLineParser parser;
    parser.addHelpOption();
    parser.addVersionOption();
    const QCommandLineOption demo(u"demo"_s, u"Dùng dữ liệu mẫu: số hội thoại, số tin mỗi hội thoại."_s,
                                  u"hội thoại,tin"_s, u"200,2000"_s);
    const QCommandLineOption data(u"data"_s, u"Thư mục dữ liệu, nếu không dùng thư mục mặc định."_s, u"thư mục"_s);
    const QCommandLineOption open(u"open"_s, u"Mở sẵn một hội thoại."_s, u"khóa"_s);
    const QCommandLineOption screenshot(u"screenshot"_s, u"Lưu ảnh cửa sổ rồi thoát."_s, u"tệp"_s);
    const QCommandLineOption theme(u"theme"_s, u"Giao diện: light, dark, hoặc theo hệ thống."_s, u"tên"_s);
    const QCommandLineOption bench(u"bench"_s, u"Đo hiệu năng, ghi kết quả rồi thoát."_s, u"tệp"_s);
    const QCommandLineOption screen(u"screen"_s, u"Mở trên màn hình thứ mấy, tính từ 1."_s, u"số"_s);
    const QCommandLineOption hidden(u"hidden"_s, u"Mở sẵn ở khay hệ thống."_s);
    parser.addOptions({demo, data, open, screenshot, theme, bench, screen, hidden});
    parser.process(app);

    std::unique_ptr<CoreClient> core;
    std::unique_ptr<QLockFile> lock;
    QString settings;
    QLocalServer callers; // Whoever starts the application again finds the running one here.
    if (parser.isSet(demo) || parser.isSet(bench)) {
        const QStringList sizes = parser.value(demo).split(u',');
        core = CoreClient::demo(sizes.value(0).toInt(), sizes.value(1).toInt());
    } else {
        const QString folder = parser.isSet(data) ? parser.value(data)
                                                  : QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
        if (!QDir().mkpath(folder))
            return showNotice(app, u"Không tạo được thư mục dữ liệu: "_s + QDir::toNativeSeparators(folder), parser.value(theme));
        lock = std::make_unique<QLockFile>(QDir(folder).filePath(u"running.lock"_s));
        lock->setStaleLockTime(0); // Only a crash leaves one behind, and then its process is gone.
        const QString address = QStringLiteral(APP_ID) + QString::number(qHash(QDir(folder).canonicalPath()), 16);
        if (!lock->tryLock()) {
            QLocalSocket running;
            running.connectToServer(address);
            if (running.waitForConnected(2000))
                return 0; // It comes to the front.
            return showNotice(app, QStringLiteral(APP_NAME) + u" đang chạy rồi."_s, parser.value(theme));
        }
        QLocalServer::removeServer(address);
        callers.setSocketOptions(QLocalServer::UserAccessOption);
        callers.listen(address);
        core = CoreClient::open(folder);
        settings = QDir(folder).filePath(u"interface.ini"_s);
        Preferences::instance().keepIn(settings);
    }
    if (!core)
        return showNotice(app, u"Không mở được dữ liệu của %1. Các tệp vẫn còn nguyên."_s.arg(app.applicationDisplayName()), parser.value(theme));

    AccountController accounts(core.get(), settings);
    LoginController login(core.get());
    ContactModel contacts(core.get());
    ConversationModel conversations(core.get());
    MessageModel messages(core.get());
    const auto showCurrent = [&] {
        contacts.setAccount(accounts.current());
        conversations.setAccount(accounts.current());
        messages.setAccount(accounts.current());
    };
    QObject::connect(&accounts, &AccountController::currentChanged, &accounts, showCurrent);
    showCurrent();
    messages.setConversationKey(parser.value(open));

    // Measurements and pictures leave the rest of the desktop alone.
    const bool passive = parser.isSet(bench) || parser.isSet(screenshot);
    Preferences &choices = Preferences::instance();
    std::unique_ptr<QQmlApplicationEngine> engine;
    std::unique_ptr<Tray> tray = passive ? nullptr : std::make_unique<Tray>();
    std::atomic<int> frameRate = choices.frameRate();
    const auto window = [&] {
        return engine ? qobject_cast<QQuickWindow *>(engine->rootObjects().value(0)) : nullptr;
    };
    // The interface exists only while it is seen. Out of sight, only the engine goes on.
    const auto show = [&] {
        if (QQuickWindow *shown = window()) {
            shown->show();
            shown->raise();
            shown->requestActivate();
            return true;
        }
        engine = std::make_unique<QQmlApplicationEngine>();
        engine->addImageProvider(u"media"_s, new PictureProvider(core.get()));
        engine->setInitialProperties({{u"accounts"_s, QVariant::fromValue(&accounts)},
                                     {u"login"_s, QVariant::fromValue(&login)},
                                     {u"contacts"_s, QVariant::fromValue(&contacts)},
                                     {u"conversations"_s, QVariant::fromValue(&conversations)},
                                     {u"messages"_s, QVariant::fromValue(&messages)},
                                     {u"theme"_s, parser.value(theme)},
                                     {u"passive"_s, passive}});
        engine->loadFromModule("App", "Main");
        QQuickWindow *created = window();
        if (!created)
            return false;
        limitFrameRate(created, [&frameRate] { return frameRate.load(); });
        if (QScreen *target = app.screens().value(parser.value(screen).toInt() - 1)) {
            created->setScreen(target);
            QRect frame = created->geometry();
            frame.moveCenter(target->availableGeometry().center());
            created->setGeometry(frame);
        }
        QObject::connect(created, &QQuickWindow::visibleChanged, &app, [&](bool visible) {
            if (visible || !tray)
                return;
            if (!choices.stayInTray() || !tray->available())
                return app.quit();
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
            delete callers.nextPendingConnection();
            show();
        });
        setAutoStart(choices.startWithSystem());
    }
    QObject::connect(&choices, &Preferences::changed, &app, [&, starts = choices.startWithSystem()]() mutable {
        frameRate = choices.frameRate();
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
        QObject::connect(&notifier, &Notifier::arrived, tray.get(),
                         [&](const QString &account, const QString &key, const QString &title, const QString &text, int others) {
                             newsAccount = account;
                             newsKey = key;
                             if (!choices.notify())
                                 return;
                             const QString more = others > 0 ? u"\nvà %1 cuộc trò chuyện khác"_s.arg(others) : QString();
                             if (choices.notifyContent())
                                 tray->notify(title.isEmpty() ? app.applicationDisplayName() : title, text + more);
                             else
                                 tray->notify(app.applicationDisplayName(), u"Bạn có tin nhắn mới"_s);
                         });
        QObject::connect(tray.get(), &Tray::notificationChosen, &app, [&] {
            accounts.setCurrent(newsAccount);
            messages.setConversationKey(newsKey);
            show();
        });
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
