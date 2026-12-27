#include "AccountController.h"
#include "Bench.h"
#include "ContactModel.h"
#include "ConversationModel.h"
#include "FramePacing.h"
#include "LoginController.h"
#include "MessageModel.h"
#include "PictureProvider.h"
#include "RegisterTypes.h"

#include <QCommandLineParser>
#include <QDir>
#include <QGuiApplication>
#include <QLockFile>
#include <QQmlApplicationEngine>
#include <QQuickWindow>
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

int main(int argc, char *argv[])
{
    followDisplayRefreshRate();
    QGuiApplication app(argc, argv);
    qml_register_types_App();
    app.setApplicationName(QStringLiteral(APP_ID));
    app.setApplicationDisplayName(QStringLiteral(APP_NAME));
    app.setApplicationVersion(QStringLiteral(APP_VERSION));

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
    parser.addOptions({demo, data, open, screenshot, theme, bench, screen});
    parser.process(app);

    std::unique_ptr<CoreClient> core;
    std::unique_ptr<QLockFile> lock;
    QString settings;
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
        if (!lock->tryLock())
            return showNotice(app, QStringLiteral(APP_NAME) + u" đang chạy rồi."_s, parser.value(theme));
        core = CoreClient::open(folder);
        settings = QDir(folder).filePath(u"interface.ini"_s);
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

    auto engine = std::make_unique<QQmlApplicationEngine>();
    engine->addImageProvider(u"media"_s, new PictureProvider(core.get()));
    engine->setInitialProperties({{u"accounts"_s, QVariant::fromValue(&accounts)},
                                 {u"login"_s, QVariant::fromValue(&login)},
                                 {u"contacts"_s, QVariant::fromValue(&contacts)},
                                 {u"conversations"_s, QVariant::fromValue(&conversations)},
                                 {u"messages"_s, QVariant::fromValue(&messages)},
                                 {u"theme"_s, parser.value(theme)},
                                 {u"passive"_s, parser.isSet(bench) || parser.isSet(screenshot)}});
    engine->loadFromModule("App", "Main");
    if (engine->rootObjects().isEmpty())
        return 1;

    auto *window = qobject_cast<QQuickWindow *>(engine->rootObjects().first());
    if (QScreen *target = app.screens().value(parser.value(screen).toInt() - 1)) {
        window->setScreen(target);
        QRect frame = window->geometry();
        frame.moveCenter(target->availableGeometry().center());
        window->setGeometry(frame);
    }
    if (parser.isSet(screenshot)) {
        QTimer::singleShot(1500, window, [&, window] {
            app.exit(window->grabWindow().save(parser.value(screenshot)) ? 0 : 1);
        });
    }
    if (parser.isSet(bench)) {
        app.setQuitOnLastWindowClosed(false);
        startBench(window, conversations, messages, parser.value(bench), [&engine] { engine.reset(); });
    }
    return app.exec();
}
