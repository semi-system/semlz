#include "AccountController.h"
#include "AppLock.h"
#include "CallController.h"
#include "ContactModel.h"
#include "ConversationModel.h"
#include "MessageModel.h"
#include "Preferences.h"
#include "Front.h"
#include "RegisterTypes.h"
#include "WindowPlace.h"

#include <QPainter>
#include <QBuffer>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickView>
#include <QScreen>
#include <QSettings>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <functional>
#include <QPointer>

using namespace Qt::StringLiterals;

class UiTest : public QObject
{
    Q_OBJECT

    QStringList m_warnings;

    static QList<MessageRow> messages(qint64 first, qint64 last)
    {
        QList<MessageRow> rows;
        for (qint64 id = first; id <= last; ++id) {
            // Uneven heights are what makes keeping the place hard.
            const QString body = QString(u"dòng %1 "_s).arg(id).repeated(1 + int(id * 7 % 23));
            rows.append({.localId = id, .senderName = id % 3 ? u"Ánh"_s : QString(), .body = body,
                         .timestamp = 1'766'700'000'000 + id * 60'000, .outgoing = id % 3 == 0});
        }
        return rows;
    }

    std::unique_ptr<QQuickView> show(const QString &component, const QVariantMap &properties)
    {
        auto view = std::make_unique<QQuickView>();
        connect(view->engine(), &QQmlEngine::warnings, this, [this](const QList<QQmlError> &errors) {
            for (const QQmlError &error : errors)
                m_warnings.append(error.toString());
        });
        view->setInitialProperties(properties);
        view->setResizeMode(QQuickView::SizeRootObjectToView);
        view->resize(600, 700);
        view->loadFromModule("App", component);
        view->show();
        if (!QTest::qWaitForWindowExposed(view.get()) || !view->rootObject())
            return nullptr;
        return view;
    }

    static QQuickItem *itemAt(QQuickItem *list, int index)
    {
        QQuickItem *item = nullptr;
        QMetaObject::invokeMethod(list, "itemAtIndex", Q_RETURN_ARG(QQuickItem *, item), Q_ARG(int, index));
        return item;
    }

    static int rowOf(const MessageModel &model, qint64 localId)
    {
        for (int row = 0; row < model.rowCount(); ++row) {
            if (model.index(row).data(MessageModel::LocalIdRole).toLongLong() == localId)
                return row;
        }
        return -1;
    }

    static qreal topInView(QQuickItem *list, const MessageModel &model, qint64 localId)
    {
        QMetaObject::invokeMethod(list, "forceLayout");
        QQuickItem *item = itemAt(list, rowOf(model, localId));
        return item ? item->mapToItem(list, QPointF()).y() : qQNaN();
    }

    static void centre(QQuickItem *list, int row)
    {
        QMetaObject::invokeMethod(list, "positionViewAtIndex", Q_ARG(int, row), Q_ARG(int, 1));
        QMetaObject::invokeMethod(list, "forceLayout");
    }

private slots:
    void aWindowComesBackAsLargeAsItWas()
    {
        QWindow window;
        for (const Qt::WindowState before : {Qt::WindowMaximized, Qt::WindowNoState}) {
            window.setWindowState(before);
            window.setVisible(true);
            window.setWindowStates(window.windowStates() | Qt::WindowMinimized);
            bringToFront(&window);
            QVERIFY(window.isVisible());
            QCOMPARE(window.windowStates(), Qt::WindowStates(before));
        }
    }

    void theNextWindowIsWhereTheLastOneWas()
    {
        const QTemporaryDir folder;
        const QString file = folder.filePath(u"interface.ini"_s);
        QCOMPARE(WindowPlace(file).properties(), QVariantMap());
        const QRect frame(40, 60, 500, 300);
        const QVariantMap normal{{u"x"_s, 40}, {u"y"_s, 60}, {u"width"_s, 500}, {u"height"_s, 300}};
        const auto next = [&] { return WindowPlace(file).properties(); }; // As after a new start.
        {
            WindowPlace place(file);
            QWindow window;
            window.show();
            place.follow(&window);
            window.setGeometry(frame);
            QTRY_COMPARE(next(), normal);
            // Maximized, it still knows how large it is otherwise.
            window.showMaximized();
            QVariantMap maximized = normal;
            maximized[u"visibility"_s] = QWindow::Maximized;
            QTRY_COMPARE(next(), maximized);
            QCOMPARE(place.properties(), maximized);
            // Minimized or with a film on the whole screen, it is as before.
            window.showMinimized();
            QTest::qWait(400);
            QCOMPARE(next(), maximized);
            window.showFullScreen();
            QTest::qWait(400);
            QCOMPARE(next(), maximized);
            window.showNormal();
            window.setGeometry(frame);
            QTRY_COMPARE(next(), normal);
            // What was done just before it is closed counts as well.
            window.setGeometry(frame.translated(10, 0));
            window.close();
            QCOMPARE(next()[u"x"_s].toInt(), 50);
        }
        // Its display is gone, or it was larger than this one.
        QSettings(file, QSettings::IniFormat).setValue(u"window/place"_s, QRect(-5000, 60, 9000, 300));
        const QVariantMap elsewhere = next();
        QVERIFY(!elsewhere.contains(u"x"_s));
        QCOMPARE(elsewhere[u"width"_s].toInt(), QGuiApplication::primaryScreen()->availableSize().width());
        QCOMPARE(elsewhere[u"height"_s].toInt(), 300);
    }

    void initTestCase()
    {
        Preferences::instance().setProperty("language", u"vi"_s);
        qml_register_types_App();
        useCompiledInterface();
    }

    void cleanup()
    {
        QCOMPARE(m_warnings, QStringList());
    }

    void stickersMoveAndComeToRest()
    {
        // Three frames: red, green and blue.
        QImage strip(90, 30, QImage::Format_RGB32);
        for (int frame = 0; frame < 3; ++frame) {
            QPainter painter(&strip);
            painter.fillRect(frame * 30, 0, 30, 30, QList<QColor>{Qt::red, Qt::green, Qt::blue}[frame]);
        }
        QByteArray png;
        QBuffer buffer(&png);
        strip.save(&buffer, "PNG");
        const auto view = show(u"MovingSticker"_s, {{u"source"_s, QUrl(u"data:image/png;base64,"_s + QString::fromLatin1(png.toBase64()))},
                                                     {u"rounds"_s, 1}});
        QVERIFY(view);
        QQuickItem *sticker = view->rootObject();
        QTRY_COMPARE(sticker->property("frames").toInt(), 3);
        const auto color = [&] {
            const QPoint middle = sticker->mapToScene({sticker->width() / 2, sticker->height() / 2}).toPoint();
            return view->grabWindow().pixelColor(middle * view->devicePixelRatio());
        };
        QTRY_COMPARE(sticker->property("frame").toInt(), 1);
        QCOMPARE(color(), QColor(Qt::green));
        QTRY_COMPARE(sticker->property("round").toInt(), 1);
        QTest::qWait(400);
        QCOMPARE(sticker->property("frame").toInt(), 0);
        QCOMPARE(color(), QColor(Qt::red));
    }

    void opensAtTheNewestMessage()
    {
        MessageModel model;
        model.setRows(messages(0, 49));
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        QQuickItem *newest = itemAt(view->rootObject(), 0);

        QVERIFY(newest);
        const qreal bottom = newest->mapToItem(view->rootObject(), QPointF(0, newest->height())).y();
        QVERIFY(bottom <= 700 && bottom > 650);
    }

    void loadingOlderKeepsTheReadersPlace()
    {
        MessageModel model;
        model.setRows(messages(600, 649));
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        QQuickItem *list = view->rootObject();

        // The window grows to 200 rows and then slides, as the engine does it.
        for (qint64 first = 550; first >= 300; first -= 50) {
            const qint64 reading = first + 55;
            centre(list, rowOf(model, reading));
            const qreal before = topInView(list, model, reading);

            model.setRows(messages(first, qMin<qint64>(649, first + 199)));

            const qreal after = topInView(list, model, reading);
            QVERIFY2(qAbs(after - before) < 1, qPrintable(u"%1 → %2"_s.arg(before).arg(after)));
        }
    }

    void loadingNewerKeepsTheReadersPlace()
    {
        MessageModel model;
        model.setRows(messages(0, 199));
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        QQuickItem *list = view->rootObject();

        for (qint64 last = 249; last <= 449; last += 50) {
            const qint64 reading = last - 55;
            centre(list, rowOf(model, reading));
            const qreal before = topInView(list, model, reading);

            model.setRows(messages(last - 199, last));

            const qreal after = topInView(list, model, reading);
            QVERIFY2(qAbs(after - before) < 1, qPrintable(u"%1 → %2"_s.arg(before).arg(after)));
        }
    }

    void aNewMessageShowsOnlyIfTheReaderIsAtTheBottom()
    {
        MessageModel model;
        model.setRows(messages(0, 99));
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        QQuickItem *list = view->rootObject();

        model.setRows(messages(0, 100));
        QTRY_VERIFY(topInView(list, model, 100) < 700);

        centre(list, 50);
        const qreal before = topInView(list, model, 50);
        model.setRows(messages(0, 101));
        QVERIFY(qAbs(topInView(list, model, 50) - before) < 1);
    }

    void jumpingToTheEndsReachesTheFirstAndTheNewestMessage()
    {
        const auto core = CoreClient::demo(2, 1000);
        MessageModel model(core.get());
        model.setAccount(core->accounts().first().id);
        model.setConversationKey(u"d:0"_s);
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        QQuickItem *list = view->rootObject();
        QTRY_VERIFY(model.rowCount() >= 50);
        const auto idAt = [&](int row) { return model.index(row).data(MessageModel::LocalIdRole).toLongLong(); };

        const auto isAtTheTop = [&] { return idAt(model.rowCount() - 1) == 0; };
        const auto isAtTheBottom = [&] {
            QQuickItem *newest = idAt(0) == 999 ? itemAt(list, 0) : nullptr;
            return newest && qAbs(newest->mapToItem(list, QPointF(0, newest->height())).y() - 700) < 0.5;
        };
        // The reader keeps their place when rows arrive, so every push reveals some more.
        const auto pushTowards = [&](const char *end, const std::function<bool()> &reached) {
            return QTest::qWaitFor([&] {
                if (!model.loading() && !reached())
                    QMetaObject::invokeMethod(list, end);
                return reached();
            }, 15'000);
        };
        QVERIFY(pushTowards("positionViewAtEnd", isAtTheTop));

        // One jump has to end exactly at the newest message, and so does going there step by step.
        QMetaObject::invokeMethod(list, "jumpToNewest");
        QTRY_VERIFY(isAtTheBottom());
        QVERIFY(pushTowards("positionViewAtEnd", isAtTheTop));
        QVERIFY(pushTowards("positionViewAtBeginning", isAtTheBottom));
        QTest::qWait(50);
        QVERIFY(isAtTheBottom());
        QTRY_VERIFY(!model.property("loading").toBool());
    }

    void changingTheConversationKeepsNoOldRows()
    {
        const auto core = CoreClient::demo(40, 200);
        MessageModel model(core.get());
        model.setAccount(core->accounts().first().id);
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        auto *content = view->rootObject()->property("contentItem").value<QQuickItem *>();

        QSet<QQuickItem *> known;
        QList<QPointer<QQuickItem>> seen;
        for (int n = 0; n < 80; ++n) {
            model.setConversationKey((n % 40 % 4 == 3 ? u"g:%1"_s : u"d:%1"_s).arg(n % 40));
            QTRY_VERIFY(model.rowCount() > 0 && !model.loading());
            QTest::qWait(1);
            for (QQuickItem *row : content->childItems()) {
                if (!known.contains(row)) {
                    known.insert(row);
                    seen.append(row);
                }
            }
        }
        QTest::qWait(50);
        const auto alive = seen.size() - seen.count(nullptr);
        QVERIFY2(alive < 150, qPrintable(u"%1 of %2 rows are still there"_s.arg(alive).arg(seen.size())));
    }

    void aShortConversationStopsLoading()
    {
        const auto core = CoreClient::demo(2, 3);
        MessageModel model(core.get());
        model.setAccount(core->accounts().first().id);
        model.setConversationKey(u"d:0"_s);
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        QTRY_COMPARE(model.rowCount(), 3);
        QTest::qWait(100);
        QSignalSpy done(core.get(), &CoreClient::commandDone);
        QTest::qWait(200);
        QCOMPARE(done.size(), 0);
    }

    void onlyVisibleRowsAreInstantiated()
    {
        MessageModel model;
        model.setRows(messages(0, 199));
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        int created = 0;
        for (int row = 0; row < model.rowCount(); ++row)
            created += itemAt(view->rootObject(), row) != nullptr;
        QVERIFY2(created > 3 && created < 60, qPrintable(QString::number(created)));
    }

    void textIsNeverInterpretedAsMarkup()
    {
        MessageModel model;
        model.setRows({{.localId = 1, .senderName = u"<i>x</i>"_s, .body = u"<img src='http://x/y.png'><b>hi</b>"_s}});
        const auto view = show(u"MessageList"_s, {{u"model"_s, QVariant::fromValue(&model)}});
        QVERIFY(view);
        int texts = 0;
        QList<QQuickItem *> items{view->rootObject()};
        while (!items.isEmpty()) {
            QQuickItem *item = items.takeLast();
            items.append(item->childItems());
            if (const QVariant format = item->property("textFormat"); format.isValid()) {
                ++texts;
                QCOMPARE(format.toInt(), int(Qt::PlainText));
            }
        }
        QVERIFY(texts >= 2);
    }

    void theHeaderNamesTheOpenConversation()
    {
        const auto core = CoreClient::demo(30, 20);
        AppLock appLock;
        AccountController accounts(core.get());
        ContactModel contacts(core.get());
        ConversationModel conversations(core.get());
        MessageModel messages(core.get());
        CallController call;
        conversations.setAccount(core->accounts().first().id);
        messages.setAccount(core->accounts().first().id);
        messages.setConversationKey(u"g:3"_s);
        const auto view = show(u"ChatView"_s, {{u"appLock"_s, QVariant::fromValue(&appLock)}, {u"accounts"_s, QVariant::fromValue(&accounts)},
                                               {u"contacts"_s, QVariant::fromValue(&contacts)},
                                               {u"conversations"_s, QVariant::fromValue(&conversations)},
                                               {u"messages"_s, QVariant::fromValue(&messages)},
                                               {u"call"_s, QVariant::fromValue(&call)}});
        QVERIFY(view);
        QCOMPARE(view->rootObject()->property("title"), u"Nhóm 1 · Lê Hoàng Phượng"_s);

        messages.setConversationKey(u"d:2"_s);
        QCOMPARE(view->rootObject()->property("title"), u"Người dùng không tên"_s);
    }

    void shapesAppearOnlyAfterAWhile()
    {
        const auto view = show(u"Skeleton"_s, {{u"waiting"_s, true}, {u"messages"_s, true}});
        QVERIFY(view);
        QVERIFY(!view->rootObject()->property("shown").toBool());
        QTRY_VERIFY(view->rootObject()->property("shown").toBool());
        QTRY_VERIFY(view->rootObject()->childItems().size() > 0);
        view->rootObject()->setProperty("waiting", false);
        QVERIFY(!view->rootObject()->property("shown").toBool());
    }

    void darkAndLightCanBeForced()
    {
        AppLock appLock;
        AccountController accounts;
        ContactModel contacts;
        ConversationModel conversations;
        MessageModel messages;
        CallController call;
        const auto view = show(u"ChatView"_s, {{u"appLock"_s, QVariant::fromValue(&appLock)}, {u"accounts"_s, QVariant::fromValue(&accounts)},
                                               {u"contacts"_s, QVariant::fromValue(&contacts)},
                                               {u"conversations"_s, QVariant::fromValue(&conversations)},
                                               {u"messages"_s, QVariant::fromValue(&messages)},
                                               {u"call"_s, QVariant::fromValue(&call)}});
        QVERIFY(view);
        auto *theme = view->engine()->singletonInstance<QObject *>("App", "Theme");
        QVERIFY(theme);
        const auto background = [&] { return view->rootObject()->property("color").value<QColor>(); };

        theme->setProperty("choice", u"dark"_s);
        QVERIFY(background().lightnessF() < 0.2);
        theme->setProperty("choice", u"light"_s);
        QVERIFY(background().lightnessF() > 0.9);
    }

    void choosingAConversationOpensIt()
    {
        const auto core = CoreClient::demo(30, 200);
        AppLock appLock;
        AccountController accounts(core.get());
        ContactModel contacts(core.get());
        ConversationModel conversations(core.get());
        MessageModel messages(core.get());
        CallController call;
        conversations.setAccount(core->accounts().first().id);
        messages.setAccount(core->accounts().first().id);
        const auto view = show(u"ChatView"_s, {{u"appLock"_s, QVariant::fromValue(&appLock)}, {u"accounts"_s, QVariant::fromValue(&accounts)},
                                               {u"contacts"_s, QVariant::fromValue(&contacts)},
                                               {u"conversations"_s, QVariant::fromValue(&conversations)},
                                               {u"messages"_s, QVariant::fromValue(&messages)},
                                               {u"call"_s, QVariant::fromValue(&call)}});
        QVERIFY(view);
        QCOMPARE(messages.conversationKey(), QString());

        QTest::mouseClick(view.get(), Qt::LeftButton, {}, QPoint(64 + 100, 64 + 34 + 70 + 30));

        QTRY_COMPARE(messages.conversationKey(), u"d:1"_s);
        QTRY_COMPARE(messages.rowCount(), 50);
    }
};

QTEST_MAIN(UiTest)
#include "tst_ui.moc"
