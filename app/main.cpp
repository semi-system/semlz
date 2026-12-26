#include "Bench.h"
#include "ConversationModel.h"
#include "FramePacing.h"
#include "MessageModel.h"
#include "RegisterTypes.h"

#include <QCommandLineParser>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQuickWindow>
#include <QScreen>
#include <QTimer>

#include <memory>

using namespace Qt::StringLiterals;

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
    const QCommandLineOption demo(u"demo"_s, u"Dữ liệu mẫu: số hội thoại, số tin mỗi hội thoại."_s,
                                  u"hội thoại,tin"_s, u"200,2000"_s);
    const QCommandLineOption open(u"open"_s, u"Mở sẵn một hội thoại."_s, u"khóa"_s);
    const QCommandLineOption screenshot(u"screenshot"_s, u"Lưu ảnh cửa sổ rồi thoát."_s, u"tệp"_s);
    const QCommandLineOption theme(u"theme"_s, u"Giao diện: light, dark, hoặc theo hệ thống."_s, u"tên"_s);
    const QCommandLineOption bench(u"bench"_s, u"Đo hiệu năng, ghi kết quả rồi thoát."_s, u"tệp"_s);
    const QCommandLineOption screen(u"screen"_s, u"Mở trên màn hình thứ mấy, tính từ 1."_s, u"số"_s);
    parser.addOptions({demo, open, screenshot, theme, bench, screen});
    parser.process(app);

    const QStringList sizes = parser.value(demo).split(u',');
    const auto core = CoreClient::demo(sizes.value(0).toInt(), sizes.value(1).toInt());
    if (!core)
        return 1;
    ConversationModel conversations(core.get());
    MessageModel messages(core.get());
    const QString account = core->accounts().value(0).id;
    conversations.setAccount(account);
    messages.setAccount(account);
    messages.setConversationKey(parser.value(open));

    auto engine = std::make_unique<QQmlApplicationEngine>();
    engine->setInitialProperties({{u"conversations"_s, QVariant::fromValue(&conversations)},
                                 {u"messages"_s, QVariant::fromValue(&messages)},
                                 {u"theme"_s, parser.value(theme)}});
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
    }    if (parser.isSet(bench)) {
        app.setQuitOnLastWindowClosed(false);
        startBench(window, conversations, messages, parser.value(bench), [&engine] { engine.reset(); });
    }
    return app.exec();
}
