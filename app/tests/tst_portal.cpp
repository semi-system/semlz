#include "PortalShot.h"

#include <QDBusContext>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QProcess>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>
#include <QUrl>

using namespace Qt::StringLiterals;

// Stands for the desktop.
class Desktop : public QObject, protected QDBusContext
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.portal.Screenshot")

public:
    explicit Desktop(const QDBusConnection &bus) : bus(bus) { }

    QDBusConnection bus;
    QString file;
    uint response = 0;
    bool old = false; // names its answers as it likes

public slots:
    QDBusObjectPath Screenshot(const QString &, const QVariantMap &options)
    {
        const QString sender = message().service().mid(1).replace(u'.', u'_');
        const QString token = old ? u"another"_s : options.value(u"handle_token"_s).toString();
        const QString path = u"/org/freedesktop/portal/desktop/request/%1/%2"_s.arg(sender, token);
        QTimer::singleShot(old ? 100 : 0, this, [this, path] {
            QDBusMessage answer = QDBusMessage::createSignal(path, u"org.freedesktop.portal.Request"_s, u"Response"_s);
            answer << response << (response ? QVariantMap() : QVariantMap{{u"uri"_s, QUrl::fromLocalFile(file).toString()}});
            bus.send(answer);
        });
        return QDBusObjectPath(path);
    }
};

class PortalTest : public QObject
{
    Q_OBJECT

    QProcess m_daemon;
    QString m_address;
    QTemporaryDir m_folder;

    QString picture()
    {
        QImage image(400, 100, QImage::Format_RGB32);
        image.fill(Qt::red);
        const QString file = m_folder.filePath(u"Ảnh màn hình.png"_s);
        image.save(file);
        return file;
    }

private slots:
    void initTestCase()
    {
        const QString program = QStandardPaths::findExecutable(u"dbus-daemon"_s);
        if (program.isEmpty())
            QSKIP("there is no dbus-daemon");
        m_daemon.start(program, {u"--session"_s, u"--nofork"_s, u"--print-address"_s});
        QVERIFY(m_daemon.waitForReadyRead());
        m_address = QString::fromUtf8(m_daemon.readLine()).trimmed();
    }
    void cleanupTestCase()
    {
        m_daemon.kill();
        m_daemon.waitForFinished();
    }

    void aPictureComesFromTheDesktop_data()
    {
        QTest::addColumn<bool>("old");
        QTest::newRow("today") << false;
        QTest::newRow("old") << true;
    }
    void aPictureComesFromTheDesktop()
    {
        QFETCH(bool, old);
        QDBusConnection there = QDBusConnection::connectToBus(m_address, u"desktop"_s);
        Desktop desktop(there);
        desktop.old = old;
        desktop.file = picture();
        QVERIFY(there.registerService(u"org.freedesktop.portal.Desktop"_s));
        QVERIFY(there.registerObject(u"/org/freedesktop/portal/desktop"_s, &desktop, QDBusConnection::ExportAllSlots));

        PortalShot shot(QDBusConnection::connectToBus(m_address, u"ours"_s));
        QSignalSpy taken(&shot, &PortalShot::taken);
        QSignalSpy refused(&shot, &PortalShot::refused);
        shot.ask();
        shot.ask();
        QTRY_COMPARE(taken.count(), 1);
        QCOMPARE(taken.first().first().value<QImage>().size(), QSize(400, 100));
        QVERIFY(!QFile::exists(desktop.file));

        desktop.response = 1;
        shot.ask();
        QTRY_COMPARE(refused.count(), 1);
        desktop.response = 0;
        desktop.file = u"/nowhere"_s;
        shot.ask();
        QTRY_COMPARE(refused.count(), 2);
        QCOMPARE(taken.count(), 1);
        there.unregisterObject(u"/org/freedesktop/portal/desktop"_s);
        QVERIFY(there.unregisterService(u"org.freedesktop.portal.Desktop"_s));
    }

    void withoutADesktopThereIsNone()
    {
        PortalShot shot(QDBusConnection::connectToBus(m_address, u"alone"_s));
        QSignalSpy refused(&shot, &PortalShot::refused);
        shot.ask();
        QTRY_COMPARE(refused.count(), 1);
    }

    void eachDisplayGetsItsPart()
    {
        QImage all(600, 200, QImage::Format_RGB32);
        all.fill(Qt::blue);
        for (int x = 0; x < 200; ++x)
            for (int y = 0; y < 200; ++y)
                all.setPixelColor(x, y, Qt::red);
        // The second display lies to the left of the first, and everything is twice as fine.
        const auto parts = PortalShot::split(all, QRect(-100, 0, 300, 100), {QRect(0, 0, 200, 100), QRect(-100, 0, 100, 100)});
        QCOMPARE(parts.size(), 2);
        QCOMPARE(parts[0].size(), QSize(400, 200));
        QCOMPARE(parts[0].pixelColor(5, 5), QColor(Qt::blue));
        QCOMPARE(parts[1].size(), QSize(200, 200));
        QCOMPARE(parts[1].pixelColor(195, 5), QColor(Qt::red));
    }
};

QTEST_GUILESS_MAIN(PortalTest)
#include "tst_portal.moc"
