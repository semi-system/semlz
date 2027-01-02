#include "BankNumbers.h"
#include "ContactModel.h"
#include "ContentText.h"
#include "ConversationModel.h"
#include "FaceSheet.h"
#include "ForeignText.h"
#include "Language.h"
#include "Looks.h"
#include "MessageModel.h"
#include "Names.h"
#include "Preferences.h"
#include "ReminderModel.h"
#include "SearchModel.h"
#include "Support.h"
#include "TimeText.h"
#include "Updater.h"

#include <QAbstractItemModelTester>
#include <QBuffer>
#include <QPainter>
#include <QRandomGenerator>
#include <QSettings>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QRegularExpression>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

ConversationRow conversation(const QString &key, const QString &preview = u"hi"_s)
{
    return {.key = key, .title = key, .preview = preview, .timestamp = 1, .unread = 0};
}

QStringList keys(const QAbstractItemModel &model, int role)
{
    QStringList result;
    for (int row = 0; row < model.rowCount(); ++row)
        result.append(model.index(row, 0).data(role).toString());
    return result;
}

QList<MessageRow> messages(qint64 first, qint64 last)
{
    QList<MessageRow> rows;
    for (qint64 id = first; id <= last; ++id)
        rows.append({.localId = id, .senderName = {}, .body = QString::number(id), .timestamp = id});
    return rows;
}

struct Spies
{
    explicit Spies(QAbstractItemModel *model)
        : reset(model, &QAbstractItemModel::modelReset),
          inserted(model, &QAbstractItemModel::rowsInserted),
          removed(model, &QAbstractItemModel::rowsRemoved),
          moved(model, &QAbstractItemModel::rowsMoved),
          changed(model, &QAbstractItemModel::dataChanged)
    {
    }
    QSignalSpy reset, inserted, removed, moved, changed;
};

} // namespace

class ModelsTest : public QObject
{
    Q_OBJECT

private slots:
    void anInstallerIsStarted()
    {
        const QTemporaryDir folder;
        const QString told = folder.filePath(u"told.txt"_s);
#if defined(Q_OS_WIN)
        QVERIFY(Updater::run(u"cmd.exe"_s, {u"/C"_s, u"echo"_s, u"/D=in stalled>"_s + QDir::toNativeSeparators(told)}));
#else
        const QString script = folder.filePath(u"setup"_s);
        QFile file(script);
        QVERIFY(file.open(QFile::WriteOnly));
        file.write("#!/bin/sh\necho \"$1\" > \"$(dirname \"$0\")/told.txt\"\n");
        file.close();
        QVERIFY(file.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        QVERIFY(Updater::run(script, {u"/D=in stalled"_s}));
#endif
        QFile answer(told);
        QTRY_VERIFY(answer.size() > 0);
        QVERIFY(answer.open(QFile::ReadOnly));
        QCOMPARE(answer.readAll().trimmed(), QByteArray("/D=in stalled"));
        QVERIFY(!Updater::run(folder.filePath(u"nothing.exe"_s), {}));
    }

    void addressesAreFoundInTexts()
    {
        const auto found = [](const QString &text) {
            QStringList urls;
            for (const WebLink &link : linksIn(text))
                urls.append(text.sliced(link.start, link.length) + u" → "_s + link.url);
            return urls;
        };
        QCOMPARE(found(u"Xem https://example.com/a?b=1&c=2, rồi www.example.org."_s),
                 QStringList({u"https://example.com/a?b=1&c=2 → https://example.com/a?b=1&c=2"_s, u"www.example.org → https://www.example.org"_s}));
        QCOMPARE(found(u"(http://vi.wikipedia.org/wiki/Hà_Nội_(tỉnh))"_s).size(), 1);
        QVERIFY(found(u"(http://vi.wikipedia.org/wiki/Hà_Nội_(tỉnh))"_s).first().startsWith(u"http://vi.wikipedia.org/wiki/Hà_Nội_(tỉnh) "));
        QCOMPARE(found(u"zalo.me/g/abc123"_s), QStringList(u"zalo.me/g/abc123 → https://zalo.me/g/abc123"_s));
        // Also without anything before the name, as people write it.
        QCOMPARE(found(u"Vào 123chothue.example.com.vn/gia?x=1, hoặc Example.VN."_s),
                 QStringList({u"123chothue.example.com.vn/gia?x=1 → https://123chothue.example.com.vn/gia?x=1"_s, u"Example.VN → https://example.vn"_s}));
        QCOMPARE(found(u"httpbin.org và may-chu.net:8080/a"_s),
                 QStringList({u"httpbin.org → https://httpbin.org"_s, u"may-chu.net:8080/a → https://may-chu.net:8080/a"_s}));
        QCOMPARE(found(u"youtu.be/abc t.me example.co example.ai, example.jp"_s).size(), 5);
        // Addresses of mail, names of files, and what is no name.
        for (const QString &text : {u"an.com@example.com"_s, u"an@example.com.vn"_s, u"bao-cao.pdf"_s,
                                    u"example.com.xyzt"_s, u"example.community"_s, u"rồi.vn"_s, u"hỏi.com"_s, u"ftp://example.com"_s, u"C:\\example.com"_s, u"-.com"_s})
            QVERIFY2(found(text).isEmpty(), qPrintable(text));
        // Nothing but pages is ever opened.
        for (const QString &text : {u"javascript://example.com/x"_s, u"file:///c:/x.exe"_s, u"mail@www.example.com"_s, u"http://"_s, u"a.b"_s, u"https://localhost"_s})
            QCOMPARE(found(text), QStringList());
    }

    void numbersOfAccountsAreFoundInTexts()
    {
        const auto found = [](const QString &text) {
            QStringList numbers;
            for (const BankNumber &one : bankNumbersIn(text))
                numbers.append(one.number + u' ' + (one.bin.isEmpty() ? u"?"_s : bankName(one.bin)));
            return numbers.join(u", "_s);
        };
        for (const auto &[text, expected] : std::initializer_list<std::pair<QString, QString>>{
                 {u"stk vcb 0123456789"_s, u"0123456789 Vietcombank"_s},
                 {u"STK: 0123 456 789 Vietcombank"_s, u"0123456789 Vietcombank"_s},
                 {u"mb 0912345678"_s, u"0912345678 MB Bank"_s},
                 {u"VCB0123456789"_s, u"0123456789 Vietcombank"_s},
                 {u"Số tài khoản 19001234567890, ngân hàng Kỹ Thương"_s, u"19001234567890 Techcombank"_s},
                 {u"Vietcombank\n0123456789\nNGUYEN VAN A"_s, u"0123456789 Vietcombank"_s},
                 {u"STK\n0123456789\nNGUYEN VAN A\nBIDV"_s, u"0123456789 BIDV"_s},
                 {u"VCB 0123456789\nMB 9876543210"_s, u"0123456789 Vietcombank, 9876543210 MB Bank"_s},
                 {u"0123456789 VCB\n9876543210 ACB"_s, u"0123456789 Vietcombank, 9876543210 ACB"_s},
                 {u"vpbank ubank 123456789"_s, u"123456789 Ubank"_s},
                 // Which bank it is has to be certain, or nobody is told.
                 {u"stk 0123456789"_s, u"0123456789 ?"_s},
                 {u"stk 0123456789 vcb hoặc acb"_s, u"0123456789 ?"_s},
                 {u"0123456789 VCB 9876543210 stk"_s, u"0123456789 Vietcombank"_s},
                 {u"stk vcb 9704361234567890"_s, u"9704361234567890 ?"_s},
             })
            QCOMPARE(found(text), expected);
        for (const QString &text : {u"0912345678"_s, u"sđt 0912345678 vcb"_s, u"Zalo: 0912 345 678"_s, u"CCCD 012345678901"_s, u"chuyển vcb 5000000 đ"_s,
                                    u"stk nhận 1.000.000"_s, u"vcb 1.000.000đ"_s, u"mã đơn SPXVN0123456789 vcb"_s, u"acb 28-12-2026"_s,
                                    u"https://a.vn/vcb/0123456789"_s, u"vcb là ngân hàng mình hay dùng nhất, gọi 0123456789"_s, u"file nặng mb lắm 12345678"_s,
                                    u"OTP vcb 123456"_s, u"Số điện thoại\n0912345678\nVCB"_s})
            QCOMPARE(text + u": "_s + found(text), text + u": "_s);
        // The place is that in the text as it was written, whatever its letters are made of.
        const QString apart = u"Số tài khoản 0123456789 vcb"_s.normalized(QString::NormalizationForm_D);
        const BankNumber one = bankNumbersIn(apart).value(0);
        QCOMPARE(apart.sliced(one.start, one.length), u"0123456789"_s);
        QCOMPARE(one.bin, u"970436"_s);

        QCOMPARE(styledText(u"vcb 0123456789 nhé"_s, {}, {}), u"vcb <a href=\"bank:970436:0123456789\">0123456789</a> nhé"_s);
        QCOMPARE(styledText(u"www.b.vn/vcb-0123456789"_s, {}, {}).count(u"<a "_s), 1);
    }

    void numbersOfPhonesAreFoundInTexts()
    {
        const auto found = [](const QString &text) {
            static const QRegularExpression link(u"<a href=\"([^\"]*)\">([^<]*)</a>"_s);
            QStringList links;
            for (auto one = link.globalMatch(styledText(text, {}, {})); one.hasNext();) {
                const QRegularExpressionMatch match = one.next();
                links.append(match.captured(2) + u" → "_s + match.captured(1));
            }
            return links.join(u", "_s);
        };
        for (const auto &[text, expected] : std::initializer_list<std::pair<QString, QString>>{
                 {u"gọi 0912345678."_s, u"0912345678 → phone:0912345678"_s},
                 {u"SĐT:0912 345 678, 0387.654.321"_s, u"0912 345 678 → phone:0912345678, 0387.654.321 → phone:0387654321"_s},
                 {u"+84 912-345-678 (An)"_s, u"+84 912-345-678 → phone:0912345678"_s},
                 {u"84912345678"_s, u"84912345678 → phone:0912345678"_s},
                 {u"bàn 02838123456"_s, u"02838123456 → phone:02838123456"_s},
                 {u"stk vcb 0912345678"_s, u"0912345678 → bank:970436:0912345678"_s},
             })
            QCOMPARE(found(text), expected);
        for (const QString &text : {u"09123456789"_s, u"091234567"_s, u"CCCD 012345678901"_s, u"0112345678"_s, u"09-12-2026 15:30"_s, u"1.091.234.567.8"_s,
                                    u"SPX0912345678"_s, u"0912345678@example.com"_s, u"1912345678"_s})
            QVERIFY2(!found(text).contains(u"phone:"), qPrintable(text));
        QCOMPARE(found(u"https://example.com/0912345678"_s), u"https://example.com/0912345678 → https://example.com/0912345678"_s);
    }

    void theLogHearsOfTroubleButNotOfWords()
    {
        const auto at = [](const QString &words) { return Support::trouble(u"qrc:/qt/qml/App/GroupCard.qml:12:5: "_s + words); };
        QCOMPARE(at(u"TypeError: Cannot read property 'id' of undefined"_s), u"GroupCard.qml:12: TypeError: Cannot read property 'id' of undefined"_s);
        QCOMPARE(at(u"ReferenceError: row is not defined"_s), u"GroupCard.qml:12: ReferenceError: row is not defined"_s);
        QCOMPARE(at(u"TypeError: Property 'x' of object Mai gặp nhé is not a function"_s), u"GroupCard.qml:12: TypeError"_s);
        QCOMPARE(at(u"Unable to assign [undefined] to QString"_s), u"GroupCard.qml:12: Unable to assign"_s);
        QCOMPARE(at(u"QML Text: Binding loop detected for property \"width\""_s), u"GroupCard.qml:12: Binding loop"_s);
        QCOMPARE(at(u"Mai gặp nhé"_s), QString());
        QCOMPARE(Support::trouble(u"https://example.com/?who=1: Error"_s), QString());
        QCOMPARE(Support::trouble(u"Graphics device lost, cleaning up scenegraph and releasing RHI"_s), u"Graphics device lost"_s);
    }

    void whatIsForeignIsKnownByItsWords()
    {
        for (const QString &text : {u"See you at nine?"_s, u"Hello"_s, u"明天见"_s, u"내일 봐요"_s, u"Thanks for your help, talk later"_s})
            QVERIFY2(isForeign(u"vi"_s, text), qPrintable(text));
        // Also what is written without marks, or hardly is a text.
        for (const QString &text : {u"Mai gặp nhé"_s, u"mai gap nhe"_s, u"ok ban"_s, u"toi dang o nha, chieu nay di choi khong"_s, u"dc r"_s, u"👍 123"_s,
                                    u"https://example.com/some/english/words"_s, u"nghieng thuyen khuya"_s, QString()})
            QVERIFY2(!isForeign(u"vi"_s, text), qPrintable(text));
        QVERIFY(isForeign(u"en"_s, u"Mai gặp nhé"_s));
        QVERIFY(!isForeign(u"en"_s, u"See you at nine?"_s));
    }

    void facesAreCutFromTheSheet()
    {
        FaceSheet &sheet = FaceSheet::instance();
        QCOMPARE(sheet.sourceOf(u":d"_s), QString());
        QCOMPARE(styledText(u"vui :d 😀"_s, {}, {}), QString());
        QVERIFY(!sheet.take("no picture"));
        const auto png = [](const QSize &size) {
            QImage image(size, QImage::Format_RGB32);
            image.fill(Qt::white);
            // The first of the service's own.
            QPainter(&image).fillRect(41 * 64, 0, 64, 64, Qt::red);
            QByteArray bytes;
            QBuffer buffer(&bytes);
            buffer.open(QBuffer::WriteOnly);
            image.save(&buffer, "PNG");
            return bytes;
        };
        QVERIFY(!sheet.take(png({64, 64})));
        QVERIFY(!sheet.ready());
        QVERIFY(sheet.take(png({51 * 64, 41 * 64})));
        const QString red = sheet.sourceOf(u":d"_s);
        QCOMPARE(red, u"image://media/faces/41-0"_s);
        QCOMPARE(sheet.sourceOf(u":D"_s), red);
        const QImage cut = sheet.cut(u"41-0"_s, {20, 20});
        QCOMPARE(cut.size(), QSize(20, 20));
        QCOMPARE(cut.pixelColor(10, 10), QColor(Qt::red));
        QVERIFY(sheet.cut(u"51-0"_s, {20, 20}).isNull());
        for (const QString &code : FaceSheet::signs())
            QVERIFY2(!sheet.sourceOf(code).isEmpty(), qPrintable(code));

        const auto image = [&](const QString &face) {
            return u"<img src=\"%1\" width=\"21\" height=\"21\" align=\"middle\">"_s.arg(sheet.sourceOf(face));
        };
        QCOMPARE(styledText(u"vui :d 😀"_s, {}, {}), u"vui "_s + image(u":d"_s) + u' ' + image(u"😀"_s));
        // With and without the mark for a picture, with a colour of skin, and a flag of two letters.
        QCOMPARE(styledText(u"❤️❤👍🏽🇻🇳"_s, {}, {}), image(u"❤"_s) + image(u"❤"_s) + image(u"👍🏽"_s) + image(u"🇻🇳"_s));
        // Alone, or with a few others, they are what is said.
        const auto large = [&](const QString &face) { return image(face).replace(u"\"21\""_s, u"\"38\""_s); };
        QCOMPARE(styledText(u":-dig"_s, {}, {}), large(u":-dig"_s));
        QCOMPARE(styledText(u":d 😀 ❤️"_s, {}, {}), large(u":d"_s) + u' ' + large(u"😀"_s) + u' ' + large(u"❤"_s));
        QCOMPARE(styledText(u"😀😀😀😀"_s, {}, {}), image(u"😀"_s).repeated(4));
        // Newer ones and ordinary signs stay letters.
        QCOMPARE(styledText(u"🥸 © ™ → 1"_s, {}, {}), QString());
        QCOMPARE(styledText(u"👩‍🚀"_s, {}, {}), QString());
        sheet.forget();
        QCOMPARE(styledText(u"vui :d"_s, {}, {}), QString());
    }

    void someAddressesAreDoubtful()
    {
        const auto doubt = [](const QString &url) { return MessageModel::doubtAbout(url); };
        for (const QString &fine : {u"https://github.com/semi-system/semlz"_s, u"https://www.vietcombank.com.vn"_s, u"http://example.com:8080/a?b=c.exe"_s,
                                    u"https://zalo.me/g/abc"_s, u"https://a.vn/main.js"_s, u"https://a.vn/@name"_s, u"https://9gag.com/x"_s, u"https://a.vn/.exe/"_s})
            QCOMPARE(fine + u' ' + doubt(fine), fine + u' ');
        QCOMPARE(doubt(u"https://vietcombank.com.vn@example.com/login"_s), u"disguised"_s);
        QCOMPARE(MessageModel::serverOf(u"https://vietcombank.com.vn@example.com/login"_s), u"example.com"_s);
        QCOMPARE(doubt(u"https://vietcomb\u0430nk.com/"_s), u"letters"_s); // The Cyrillic one.
        QCOMPARE(doubt(u"https://xn--vietcombnk-x4a.com/"_s), u"letters"_s);
        for (const QString &number : {u"http://203.0.113.7/a"_s, u"http://3405803783/"_s, u"http://[2001:db8::1]/"_s})
            QCOMPARE(number + doubt(number), number + u"numbers"_s);
        for (const QString &program : {u"https://a.vn/Setup.EXE"_s, u"https://a.vn/x/zalo.apk?v=1"_s, u"https://a.vn/hoa%20don.pdf.scr"_s})
            QCOMPARE(program + doubt(program), program + u"program"_s);
    }

    void addressesInTextsAreLinks()
    {
        QCOMPARE(styledText(u"a www.b.vn/?x=1&y=2 c"_s, {}, {}), u"a <a href=\"https://www.b.vn/?x=1&amp;y=2\">www.b.vn/?x=1&amp;y=2</a> c"_s);
        // A style that begins in the middle does not break the address.
        QCOMPARE(styledText(u"www.b.vn"_s, {}, {{.start = 4, .length = 4, .look = u"b"_s}}),
                 u"<a href=\"https://www.b.vn\">www.</a><a href=\"https://www.b.vn\"><b>b.vn</b></a>"_s);
        QCOMPARE(styledText(u"nothing. here"_s, {}, {}), QString());
    }

    void init() { Preferences::instance().setProperty("language", u"vi"_s); }

    void textsComeInTheChosenLanguage()
    {
        QCOMPARE(words(u"app.close"_s), u"Đóng"_s);
        Preferences::instance().setProperty("language", u"en"_s);
        QCOMPARE(words(u"app.close"_s), u"Close"_s);
        QCOMPARE(words(u"files.fileCount"_s, {{u"count"_s, 1}}), u"1 file"_s);
        QCOMPARE(words(u"files.fileCount"_s, {{u"count"_s, 1234}}), u"1,234 files"_s);
        QCOMPARE(words(u"chat.drop"_s, {{u"name"_s, u"{app} {name}"_s}}), u"Drop here to send to {app} {name}"_s);
        QCOMPARE(words(u"login.problem.noCode"_s, {{u"code"_s, 9001}}).count(u"9001"_s), 1);
        QCOMPARE(words(u"no.such"_s), u"no.such"_s);
        QCOMPARE(sizeText(1258291), u"1.2 MB"_s);
        QCOMPARE(dayText(QDateTime(QDate(2025, 12, 28), QTime(12, 0)).toMSecsSinceEpoch(), QDateTime(QDate(2026, 3, 1), QTime(9, 0))),
                 u"Sunday, 28 December 2025"_s);
        QCOMPARE(nameText(u"\u0001notes"_s), u"My notes"_s);
    }

    void textIsShownInItsStyles()
    {
        const auto shown = [](const QString &text, const QList<Style> &styles, const QList<Mention> &names = {}) {
            return styledText(text, names, styles);
        };
        QCOMPARE(shown(u"một hai"_s, {}), QString());
        QCOMPARE(shown(u"một hai"_s, {{0, 3, u"b"_s}}), u"<b>một</b> hai"_s);
        QCOMPARE(shown(u"a<b\nc"_s, {{0, 5, u"i,c_DB342E"_s}, {2, 1, u"s"_s}}),
                 u"<i><font color=\"#db342e\">a&lt;</font></i><i><s><font color=\"#db342e\">b</font></s></i>"
                 "<i><font color=\"#db342e\"><br>c</font></i>"_s);
        QCOMPARE(shown(u"x\ny\nz"_s, {{0, 3, u"lst_2"_s}, {4, 1, u"lst_1"_s}}), u"1. x<br>2. y<br>• z"_s);
        QCOMPARE(shown(u"@Ánh ơi"_s, {{5, 2, u"u"_s}}, {{.userId = u"7"_s, .start = 0, .length = 4}}), u"<a href=\"person:7\"><b>@Ánh</b></a> <u>ơi</u>"_s);
        // Everyone is nobody whose card could be shown.
        QCOMPARE(shown(u"@All ơi"_s, {}, {{.userId = {}, .start = 0, .length = 4}}), u"<b>@All</b> ơi"_s);
        // A name that looks like an address is still that person.
        QCOMPARE(shown(u"@www.b.vn www.c.vn"_s, {}, {{.userId = u"7"_s, .start = 0, .length = 9}}),
                 u"<a href=\"person:7\"><b>@www.b.vn</b></a> <a href=\"https://www.c.vn\">www.c.vn</a>"_s);
        // What is unknown, outside, or a colour of someone's own is left out.
        QCOMPARE(shown(u"abc"_s, {{9, 2, u"b"_s}, {0, 3, u"c_ffffff"_s}, {0, 3, u"zz,f_"_s}}), QString());
        QCOMPARE(shown(u"abc"_s, {{1, 4000000000, u"b"_s}}), u"a<b>bc</b>"_s);
    }

    void theSystemDecidesIfNobodyChose()
    {
        const QStringList have{u"en"_s, u"vi"_s, u"pt-BR"_s};
        QCOMPARE(Language::bestOf({u"vi-VN"_s, u"en-US"_s}, have), u"vi"_s);
        QCOMPARE(Language::bestOf({u"pt-PT"_s}, have), u"pt-BR"_s);
        QCOMPARE(Language::bestOf({u"ja-JP"_s}, have), u"en"_s);
    }

    void peopleCanBringTheirOwnLanguages()
    {
        QTemporaryDir folder;
        const auto write = [&](const QString &name, const QByteArray &json) {
            QFile file(folder.filePath(name));
            QVERIFY(file.open(QIODevice::WriteOnly) && file.write(json) == json.size());
        };
        write(u"mine.json"_s, R"({"code": "vi-Hue", "name": "Huế", "fallback": "vi",
            "texts": {"app.close": "Đóng lại hí", "app.open": "<img src='https://a.b/c'>", "app.cancel": 5}})");
        write(u"ours.json"_s, R"({"code": "en", "texts": {"app.close": "Shut"}})");
        write(u"bad.json"_s, "{\n\"code\": \"xx\",\n oops}");
        write(u"empty.json"_s, "");
        Language &language = Language::instance();
        QSignalSpy changed(&language, &Language::changed);
        language.lookIn(folder.path());
        QCOMPARE(language.unusable(), QStringList({u"bad.json:3"_s, u"empty.json:1"_s}));
        QCOMPARE(language.available().size(), 3);
        QCOMPARE(language.available().last().toMap()[u"name"_s].toString(), u"Huế"_s);
        Preferences::instance().setProperty("language", u"vi-Hue"_s);
        QCOMPARE(changed.size(), 2);
        QCOMPARE(words(u"app.close"_s), u"Đóng lại hí"_s);
        QCOMPARE(words(u"app.cancel"_s), u"Hủy"_s);
        QCOMPARE(words(u"app.open"_s), u"Mở"_s); // Marks are refused.
        QCOMPARE(sizeText(1258291), u"1,2 MB"_s);
        Preferences::instance().setProperty("language", u"en"_s);
        QCOMPARE(words(u"app.close"_s), u"Shut"_s);
        QCOMPARE(words(u"app.cancel"_s), u"Cancel"_s);

        QVERIFY(language.writeSamples() && language.writeSamples());
        language.reload();
        QCOMPARE(language.available().size(), 3); // Samples are no languages.
        QVERIFY(QFile::exists(folder.filePath(u"vi.json.sample"_s)));
        // One that is gone gives way to that of the system.
        Preferences::instance().setProperty("language", u"vi-Hue"_s);
        QFile::remove(folder.filePath(u"mine.json"_s));
        language.reload();
        QVERIFY(language.code() != u"vi-Hue");
        language.lookIn({});
    }

    void listsFollowTheLanguage()
    {
        ConversationModel model;
        ConversationRow mine = conversation(u"d:1"_s);
        mine.previewOutgoing = true;
        model.setRows({mine});
        const auto preview = [&] { return model.index(0).data(ConversationModel::PreviewRole).toString(); };
        QCOMPARE(preview(), u"Bạn: hi"_s);
        QSignalSpy changed(&model, &QAbstractItemModel::dataChanged);
        Preferences::instance().setProperty("language", u"en"_s);
        QCOMPARE(changed.size(), 1);
        QCOMPARE(preview(), u"You: hi"_s);
    }

    void choicesAreKeptAndOnlyWhatDiffers()
    {
        QTemporaryDir folder;
        const QString file = folder.filePath(u"interface.ini"_s);
        {
            QSettings byHand(file, QSettings::IniFormat);
            byHand.setValue(u"choices/textSize"_s, u"riêng"_s);
            byHand.setValue(u"choices/frameRate"_s, u"60"_s);
        }
        Preferences &choices = Preferences::instance();
        choices.keepIn(file);
        QCOMPARE(choices.frameRate(), 60);
        QCOMPARE(choices.property("textSize").toInt(), 15);
        choices.setProperty("tellSeen", false);
        choices.setProperty("theme", u"dark"_s);
        choices.setProperty("theme", u"system"_s);
        const QSettings saved(file, QSettings::IniFormat);
        QCOMPARE(saved.value(u"choices/tellSeen"_s).toString(), u"false"_s);
        QVERIFY(!saved.contains(u"choices/theme"_s));
        choices.reset();
        QVERIFY(choices.property("tellSeen").toBool());
        QCOMPARE(choices.frameRate(), 0);
    }

    void accountsHaveChoicesOfTheirOwn()
    {
        const QTemporaryDir folder;
        const QString file = folder.filePath(u"interface.ini"_s);
        for (const char *account : {"one", "two"})
            QVERIFY(QDir(folder.path()).mkpath(u"accounts/"_s + QLatin1String(account)));
        Preferences &choices = Preferences::instance();
        const auto away = qScopeGuard([&] {
            choices.keepIn(QString());
            choices.reset();
        });
        choices.keepIn(file);
        // From before accounts had any of their own.
        choices.setProperty("tellSeen", false);
        choices.useAccount(u"one"_s);
        QVERIFY2(!choices.property("tellSeen").toBool(), "what was chosen before holds for everyone at first");
        choices.setProperty("tellSeen", true);
        choices.setProperty("notify", false);
        choices.setProperty("theme", u"dark"_s);

        choices.useAccount(u"two"_s);
        QVERIFY(!choices.property("tellSeen").toBool() && choices.property("notify").toBool());
        QCOMPARE(choices.theme(), u"dark"_s);
        QVERIFY(!choices.choiceOf(u"one"_s, "notify").toBool() && choices.choiceOf(u"two"_s, "notify").toBool());
        choices.useAccount(u"one"_s);
        QVERIFY(choices.property("tellSeen").toBool() && !choices.property("notify").toBool());

        // After a new start.
        choices.keepIn(file);
        choices.useAccount(u"one"_s);
        QVERIFY(choices.property("tellSeen").toBool() && !choices.property("notify").toBool());
        // They go together with the account.
        QVERIFY(QFile::exists(folder.filePath(u"accounts/one/interface.ini"_s)));
        QVERIFY(!QSettings(file, QSettings::IniFormat).contains(u"choices/notify"_s));
    }

    void foundWordsAreMarked()
    {
        QCOMPARE(SearchModel::marked(u"Tuần này họp Dự án <b>"_s, u"du hop"_s), u"Tuần này <b>họp</b> <b>Dự</b> án &lt;b&gt;"_s);
        QCOMPARE(SearchModel::marked(u"Đường đi"_s, u"duong"_s), u"<b>Đường</b> đi"_s);
        QCOMPARE(SearchModel::marked(u"xung"_s, u"un"_s), u"xung"_s);
        const QString far = SearchModel::marked(QString(100, u'a') + u" họp"_s, u"hop"_s);
        QVERIFY(far.startsWith(u"…") && far.endsWith(u"<b>họp</b>"));
    }

    void recalledMessagesFollowTheChoice()
    {
        MessageModel model;
        const MessageRow gone{.localId = 1, .body = u"bí mật"_s, .timestamp = 1, .recalled = true};
        const MessageRow there{.localId = 2, .body = u"còn"_s, .timestamp = 2};
        const auto body = [&](int row) { return model.index(row).data(MessageModel::BodyRole).toString(); };
        model.setRows({gone, there});
        QCOMPARE(body(1), u"Tin nhắn đã được thu hồi"_s);
        model.setRecalledStyle(u"show"_s);
        QCOMPARE(body(1), u"bí mật"_s);
        QVERIFY(!model.index(1).data(MessageModel::RevealableRole).toBool());
        model.setRecalledStyle(u"hide"_s);
        model.setRows({gone, there});
        QCOMPARE(model.rowCount(), 1);
    }

    void contentIsPutInWords()
    {
        QCOMPARE(contentText(MessageKind::Text, u"chữ"_s), u"chữ"_s);
        QCOMPARE(contentText(MessageKind::Photo, {}), u"Hình ảnh"_s);
        QCOMPARE(contentText(MessageKind::Photo, u"Biển"_s), u"Hình ảnh: Biển"_s);
        QCOMPARE(contentText(MessageKind::File, u"a.pdf"_s), u"Tệp: a.pdf"_s);
        QCOMPARE(fileDetail(u"Lịch trình.pdf"_s, 880640), u"PDF · 860 KB"_s);
        QCOMPARE(fileDetail(u"không đuôi"_s, 0), QString());
        QCOMPARE(sizeText(12), u"12 B"_s);
        QCOMPARE(sizeText(1258291), u"1,2 MB"_s);
        QCOMPARE(sizeText(1023 * 1024), u"1 MB"_s);
        QCOMPARE(sizeText(5ull << 30), u"5 GB"_s);
        QCOMPARE(durationText(12'400), u"0:12"_s);
        QCOMPARE(durationText(3'900'000), u"1:05:00"_s);
        QCOMPARE(reactionEmoji(u"/-heart"_s), u"❤️"_s);
        QCOMPARE(reactionEmoji(u"chưa biết"_s), u"🙂"_s);
        QCOMPARE(reactionEmoji(u"🎄"_s), u"🎄"_s);
    }

    void whatHappensToAGroupIsPutInWords()
    {
        const auto told = [](const QStringList &parts) { return contentText(MessageKind::Notice, u"\u0001group\t"_s + parts.join(u'\t')); };
        const QString you = u"\u0001you"_s;
        QCOMPARE(told({u"update_avatar"_s, u"An"_s, {}, u"0"_s, {}}), u"An đổi ảnh đại diện nhóm"_s);
        QCOMPARE(told({u"update_avatar"_s, {}, {}, u"0"_s, {}}), u"Có người đổi ảnh đại diện nhóm"_s);
        QCOMPARE(told({u"update"_s, you, {}, u"0"_s, u"Đi biển"_s}), u"Bạn đổi tên nhóm thành “Đi biển”"_s);
        QCOMPARE(told({u"join"_s, you, u"An\u0002Bình"_s, u"4"_s, {}}), u"An, Bình, 4 người khác được bạn thêm vào nhóm"_s);
        QCOMPARE(told({u"add_admin"_s, u"An"_s, you, u"0"_s, {}}), u"Bạn trở thành phó nhóm"_s);
        QCOMPARE(contentText(MessageKind::Notice, u"An đã ghim tin"_s), u"An đã ghim tin"_s);
    }

    void signsThatAreFacesAreDrawn()
    {
        const auto drawn = [](const QString &text) { return contentText(MessageKind::Text, text); };
        QCOMPARE(drawn(u":))"_s), u"😎"_s);
        QCOMPARE(drawn(u"Ok nha :-(( /-HEART\n:d"_s), u"Ok nha 😭 ❤️\n😁"_s);
        QCOMPARE(drawn(u":)):))/-strong"_s), u"😎😎👍"_s);
        // Only on their own, as in the official clients.
        for (const QString &text : {u"chào:))"_s, u"https://a.vn/:)"_s, u"10:30"_s, u"a - b"_s, u":))a"_s, u":"_s, QString()})
            QCOMPARE(drawn(text), text);
        QCOMPARE(contentText(MessageKind::File, u":).pdf"_s), u"Tệp: :).pdf"_s);
        // Beside what has styles or leads somewhere, at the right place.
        QCOMPARE(styledText(u"đậm :)) hết"_s, {}, {{.start = 0, .length = 3, .look = u"b"_s}}), u"<b>đậm</b> 😎 hết"_s);
        QCOMPARE(styledText(u"a :)) b"_s, {}, {{.start = 0, .length = 7, .look = u"b"_s}}), u"<b>a </b><b>😎</b><b> b</b>"_s);
    }

    void theListCanBeNarrowedDown()
    {
        ConversationModel model;
        QList<ConversationRow> rows{conversation(u"d:1"_s), conversation(u"d:2"_s), conversation(u"g:3"_s)};
        rows[1].unread = 2;
        rows[2].label = 7;
        rows[0].mutedUntil = QDateTime::currentMSecsSinceEpoch() + 300;
        model.setRows(rows);
        model.setLabels({{.id = 7, .name = u"Nhà"_s, .color = u"#00ff00"_s}});
        QCOMPARE(model.index(2).data(ConversationModel::LabelColorRole), u"#00ff00"_s);
        QCOMPARE(model.index(1).data(ConversationModel::LabelColorRole), QString());
        model.setFilter(u"unread"_s);
        QCOMPARE(keys(model, ConversationModel::KeyRole), QStringList{u"d:2"_s});
        QCOMPARE(model.titleOf(u"d:1"_s), u"d:1"_s); // Known, although not listed.
        model.setFilter(u"7"_s);
        QCOMPARE(keys(model, ConversationModel::KeyRole), QStringList{u"g:3"_s});
        model.setLabels({});
        QCOMPARE(model.filter(), QString());
        QCOMPARE(model.rowCount(), 3);

        // Silence ends by itself.
        QSignalSpy changed(&model, &QAbstractItemModel::dataChanged);
        QVERIFY(model.index(0).data(ConversationModel::MutedRole).toBool());
        QTRY_VERIFY(!model.index(0).data(ConversationModel::MutedRole).toBool());
        QTRY_VERIFY(!changed.isEmpty());
    }

    void aTimeIsReadAsPeopleWriteIt()
    {
        const QString year = QString::number(QDate::currentDate().year() + 1);
        const qint64 time = QDateTime(QDate(year.toInt(), 3, 2), QTime(9, 5)).toMSecsSinceEpoch();
        QCOMPARE(ReminderModel::timeOf(u"2/3/"_s + year, u"9:05"_s), time);
        QCOMPARE(ReminderModel::timeOf(u" 02/03/"_s + year, u"09:5 "_s), time);
        for (const auto &[day, clock] : {std::pair{u"30/2/"_s + year, u"9:00"_s}, {u"2/3/"_s + year, u"24:00"_s}, {u"2/3/2020"_s, u"9:00"_s}, {QString(), QString()}})
            QCOMPARE(ReminderModel::timeOf(day, clock), 0);
        QVERIFY(ReminderModel::soon() > QDateTime::currentMSecsSinceEpoch());
    }

    void silenceLastsAsLongAsItSays()
    {
        const auto until = [](int day, int hour) {
            return ConversationModel::lengthOf(ConversationModel::UntilMorning, QDateTime({2026, 12, day}, {hour, 0}));
        };
        QCOMPARE(until(27, 22), 10 * 3600);
        QCOMPARE(until(28, 6), 2 * 3600);
        QCOMPARE(until(28, 8), 24 * 3600);
        QCOMPARE(ConversationModel::lengthOf(ConversationModel::Always, {}), -1);
        QCOMPARE(ConversationModel::lengthOf(ConversationModel::NotAtAll, {}), 0);
    }

    void previewsNameWhatHasNoWords()
    {
        ConversationModel model;
        ConversationRow row = conversation(u"d:1"_s, {});
        row.previewKind = MessageKind::Sticker;
        row.previewOutgoing = true;
        model.setRows({row});
        QCOMPARE(model.index(0).data(ConversationModel::PreviewRole), u"Bạn: Nhãn dán"_s);
    }

    void messagesShowWhatTheyAre()
    {
        MessageModel model;
        MessageRow file{.localId = 1, .senderName = u"An"_s, .body = u"a.pdf"_s, .timestamp = 1, .kind = MessageKind::File};
        file.attachment = {.url = u"https://f.zdn.vn/1"_s, .name = u"a.pdf"_s, .size = 2048};
        file.quote = {.serverId = u"5"_s, .clientId = {}, .kind = MessageKind::Photo, .senderName = u"Bình"_s, .text = {}};
        file.reactions = {{.icon = u"/-heart"_s, .count = 2, .mine = true}};
        MessageRow gone{.localId = 2, .body = {}, .timestamp = 2, .kind = MessageKind::Photo, .recalled = true};
        model.setRows({file, gone});
        const auto at = [&](int row, int role) { return model.index(row).data(role); };
        QCOMPARE(at(1, MessageModel::KindRole).toInt(), int(MessageModel::File));
        QCOMPARE(at(1, MessageModel::NameRole), u"a.pdf"_s);
        QCOMPARE(at(1, MessageModel::DetailRole), u"PDF · 2 KB"_s);
        QCOMPARE(at(1, MessageModel::QuoteTextRole), u"Hình ảnh"_s);
        QCOMPARE(at(1, MessageModel::ReactionsRole).toList()[0].toMap()[u"picture"_s], u"❤️"_s);
        QCOMPARE(at(0, MessageModel::BodyRole), u"Tin nhắn đã được thu hồi"_s);
        QVERIFY(at(0, MessageModel::RevealableRole).toBool());
        QCOMPARE(model.quoted(1)[u"text"_s], u"Tệp: a.pdf"_s);
        QVERIFY(model.quoted(99).isEmpty());
    }

    void picturesSentTogetherAreOneRow()
    {
        MessageModel model;
        QAbstractItemModelTester tester(&model);
        const auto photo = [](qint64 id, const QString &album) {
            MessageRow row{.localId = id, .senderId = u"1"_s, .timestamp = id, .kind = MessageKind::Photo};
            row.attachment = {.url = u"https://p.zdn.vn/%1.jpg"_s.arg(id), .album = album};
            return row;
        };
        QList<MessageRow> rows{photo(1, u"a"_s), photo(2, u"a"_s), photo(3, u"b"_s), photo(4, {}), photo(5, {})};
        rows[0].body = u"Biển"_s;
        rows[0].reactions = {{.icon = u":>"_s, .count = 1}};
        rows[1].reactions = {{.icon = u":>"_s, .count = 2, .mine = true}};
        model.setRows(rows);
        const auto pictures = [&](int row) { return model.index(row).data(MessageModel::PicturesRole).toList().size(); };
        QCOMPARE(model.rowCount(), 4);
        QCOMPARE(pictures(3), 2);
        QCOMPARE(pictures(2), 1);
        QCOMPARE(model.index(3).data(MessageModel::BodyRole), u"Biển"_s);
        const QVariantMap sum = model.index(3).data(MessageModel::ReactionsRole).toList()[0].toMap();
        QCOMPARE(sum[u"count"_s].toInt(), 3);
        QVERIFY(sum[u"mine"_s].toBool());
        QCOMPARE(model.allPictures().size(), 5);
        QCOMPARE(model.quoted(1)[u"text"_s], u"Hình ảnh: Biển"_s);

        // One that failed has to be repairable by itself.
        rows[1].state = MessageRow::Failed;
        model.setRows(rows);
        QCOMPARE(model.rowCount(), 5);
        rows[0].recalled = true;
        rows[1].state = MessageRow::Sent;
        model.setRows(rows);
        QCOMPARE(model.rowCount(), 5);
        QCOMPARE(model.allPictures().size(), 4);
    }

    void movedConversationEmitsMoveNotReset()
    {
        ConversationModel model;
        QAbstractItemModelTester tester(&model);
        model.setRows({conversation(u"a"_s), conversation(u"b"_s), conversation(u"c"_s)});
        Spies spies(&model);

        model.setRows({conversation(u"c"_s, u"new"_s), conversation(u"a"_s), conversation(u"b"_s)});

        QCOMPARE(keys(model, ConversationModel::KeyRole), (QStringList{u"c"_s, u"a"_s, u"b"_s}));
        QCOMPARE(model.index(0).data(ConversationModel::PreviewRole), u"new"_s);
        QCOMPARE(spies.moved.size(), 1);
        QCOMPARE(spies.changed.size(), 1);
        QCOMPARE(spies.reset.size() + spies.inserted.size() + spies.removed.size(), 0);
    }

    void aRepeatedKeyIsShownOnce()
    {
        const auto a = conversation(u"a"_s), b = conversation(u"b"_s);
        const QList<QPair<QList<ConversationRow>, QList<ConversationRow>>> cases{
            {{a, b}, {a, a, b}}, {{a}, {a, a}}, {{}, {a, a, b, a}}, {{b, a}, {a, b, a, b}}};
        for (const auto &[before, after] : cases) {
            ConversationModel model;
            QAbstractItemModelTester tester(&model);
            model.setRows(before);
            model.setRows(after);
            QStringList unique;
            for (const auto &row : after) {
                if (!unique.contains(row.key))
                    unique.append(row.key);
            }
            QCOMPARE(keys(model, ConversationModel::KeyRole), unique);
        }
    }

    void changedPreviewEmitsDataChangedForOneRow()
    {
        ConversationModel model;
        QAbstractItemModelTester tester(&model);
        model.setRows({conversation(u"a"_s), conversation(u"b"_s), conversation(u"c"_s)});
        Spies spies(&model);

        model.setRows({conversation(u"a"_s), conversation(u"b"_s, u"new"_s), conversation(u"c"_s)});

        QCOMPARE(spies.changed.size(), 1);
        QCOMPARE(spies.changed[0][0].toModelIndex().row(), 1);
        QCOMPARE(spies.changed[0][1].toModelIndex().row(), 1);
        QCOMPARE(spies.reset.size() + spies.inserted.size() + spies.removed.size() + spies.moved.size(), 0);
    }

    void unchangedRowsEmitNothing()
    {
        ConversationModel model;
        model.setRows({conversation(u"a"_s), conversation(u"b"_s)});
        Spies spies(&model);

        model.setRows({conversation(u"a"_s), conversation(u"b"_s)});

        QCOMPARE(spies.reset.size() + spies.inserted.size() + spies.removed.size()
                     + spies.moved.size() + spies.changed.size(), 0);
    }

    void anyRearrangementEndsUpRight()
    {
        ConversationModel model;
        QAbstractItemModelTester tester(&model);
        Spies spies(&model);
        QRandomGenerator random(20261226);

        for (int round = 0; round < 300; ++round) {
            QList<ConversationRow> next;
            for (int n = 0; n < 12; ++n) {
                if (random.bounded(3))
                    next.insert(random.bounded(next.size() + 1),
                                conversation(QString::number(n), QString::number(random.bounded(2))));
            }
            // A key the engine wrongly repeats must not crash or confuse the list.
            QList<ConversationRow> sent = next;
            for (int n = random.bounded(3); n > 0 && !next.isEmpty(); --n)
                sent.append(next[random.bounded(next.size())]);
            model.setRows(sent);

            QCOMPARE(model.rowCount(), next.size());
            for (int row = 0; row < next.size(); ++row) {
                QCOMPARE(model.index(row).data(ConversationModel::KeyRole), next[row].key);
                QCOMPARE(model.index(row).data(ConversationModel::PreviewRole), next[row].preview);
            }
        }
        QCOMPARE(spies.reset.size(), 0);
    }

    void olderMessagesAreAppended()
    {
        MessageModel model;
        QAbstractItemModelTester tester(&model);
        model.setRows(messages(50, 99));
        QCOMPARE(model.index(0).data(MessageModel::LocalIdRole).toLongLong(), 99);
        Spies spies(&model);

        model.setRows(messages(0, 99));

        QCOMPARE(spies.inserted.size(), 1);
        QCOMPARE(spies.inserted[0][1].toInt(), 50);
        QCOMPARE(spies.inserted[0][2].toInt(), 99);
        QCOMPARE(spies.reset.size() + spies.removed.size() + spies.moved.size(), 0);
        // The oldest row so far got a neighbour. No other row looks different.
        for (const auto &change : spies.changed)
            QCOMPARE(change[0].toModelIndex().row(), 49);
    }

    void slidingWindowRemovesOneEndAndInsertsTheOther()
    {
        MessageModel model;
        QAbstractItemModelTester tester(&model);
        model.setRows(messages(100, 299));
        Spies spies(&model);

        model.setRows(messages(50, 249));

        QCOMPARE(model.rowCount(), 199); // How the newest one looks is not known yet.
        QCOMPARE(spies.removed.size(), 1);
        QCOMPARE(spies.inserted.size(), 1);
        QCOMPARE(spies.reset.size() + spies.moved.size(), 0);
        QVERIFY(spies.changed.size() <= 2); // The rows next to the ends.
    }

    // A view reads a row as soon as it is told of a change, when others may not have changed yet.
    void whatAViewReadsDuringAnUpdateIsRight()
    {
        const auto day = [](int number) { return QDateTime(QDate(2026, 12, number), QTime(9, 0)).toMSecsSinceEpoch(); };
        const auto rowsAt = [](qint64 time, int count) {
            QList<MessageRow> rows;
            for (int n = 1; n <= count; ++n)
                rows.append({.localId = n, .body = u"x"_s, .timestamp = time + n, .outgoing = true});
            return rows;
        };
        MessageModel model;
        QHash<qint64, QString> seen;
        const auto read = [&](int first, int last) {
            for (int row = first; row <= last; ++row) {
                const QModelIndex index = model.index(row);
                seen.insert(index.data(MessageModel::LocalIdRole).toLongLong(), index.data(MessageModel::DayRole).toString()
                                + index.data(MessageModel::FirstInGroupRole).toString());
            }
        };
        connect(&model, &MessageModel::dataChanged, this, [&](const QModelIndex &first, const QModelIndex &last) { read(first.row(), last.row()); });
        connect(&model, &MessageModel::rowsInserted, this, [&](const QModelIndex &, int first, int last) { read(first, last); });
        model.setRows(rowsAt(day(20), 4));
        model.setRows(rowsAt(day(12), 6)); // The server knows the time better.
        const QHash<qint64, QString> shown = seen;
        read(0, 5);
        QCOMPARE(shown, seen);
        QCOMPARE(seen.values().filter(u"12"_s).size(), 1);
    }

    void messagesByOnePersonInARowAreAGroup()
    {
        const qint64 day = QDateTime(QDate(2026, 12, 21), QTime(9, 0)).toMSecsSinceEpoch();
        const auto message = [&](qint64 id, const QString &sender, int minutes) {
            return MessageRow{.localId = id, .senderId = sender, .body = u"x"_s,
                              .timestamp = day + minutes * 60'000, .outgoing = sender.isEmpty()};
        };
        QList<MessageRow> rows{message(1, u"a"_s, 0), message(2, u"a"_s, 1), message(3, u"b"_s, 2),
                               message(4, u"b"_s, 18), message(5, {}, 19), message(6, {}, 24 * 60)};
        MessageModel model;
        QAbstractItemModelTester tester(&model);
        model.setRows(rows);

        const auto shape = [&](qint64 id) {
            const QModelIndex row = model.index(int(rows.size() - id));
            return QString((row.data(MessageModel::FirstInGroupRole).toBool() ? u"first "_s : QString())
                           + (row.data(MessageModel::LastInGroupRole).toBool() ? u"last"_s : QString()));
        };
        QCOMPARE(shape(1), u"first "_s);
        QCOMPARE(shape(2), u"last"_s);
        QCOMPARE(shape(3), u"first last"_s); // More than a quarter of an hour before the next.
        QCOMPARE(shape(4), u"first last"_s);
        QCOMPARE(shape(5), u"first last"_s);
        // What goes away by itself has a sign below it, which must not stand for others.
        rows[1].passing = true;
        model.setRows(rows);
        QCOMPARE(shape(1), u"first last"_s);
        QCOMPARE(shape(2), u"first last"_s);
        // What happened to all of us is one group, whoever did it, so that the time is not told below each line.
        QList<MessageRow> news{message(1, u"a"_s, 0), message(2, u"a"_s, 1), message(3, u"b"_s, 14), message(4, u"b"_s, 30), message(5, u"b"_s, 31)};
        for (MessageRow &one : news)
            one.kind = MessageKind::Notice;
        news.last().kind = MessageKind::Text;
        {
            MessageModel told;
            told.setRows(news);
            QStringList times;
            for (int row = 4; row >= 0; --row)
                times.append(told.index(row).data(MessageModel::LastInGroupRole).toBool() ? u"time"_s : u"-"_s);
            QCOMPARE(times, QStringList({u"-"_s, u"-"_s, u"time"_s, u"time"_s, u"time"_s}));
        }
        const auto dayOf = [&](qint64 id) { return model.index(int(rows.size() - id)).data(MessageModel::DayRole).toString(); };
        QVERIFY(dayOf(1).startsWith(u"Thứ Hai, 21/12"_s));
        QCOMPARE(dayOf(2), QString());
        QVERIFY(dayOf(6).startsWith(u"Thứ Ba, 22/12"_s));

        // A new message ends the group further down, and only the last row has to be told.
        Spies spies(&model);
        rows.append(message(7, {}, 24 * 60 + 1));
        model.setRows(rows);
        QCOMPARE(spies.changed.size(), 1);
        QCOMPARE(spies.changed[0][0].toModelIndex().row(), 1);
        QCOMPARE(shape(6), u"first "_s);
        QCOMPARE(shape(7), u"last"_s);
    }

    void thePreviewTellsWhoWroteIt()
    {
        ConversationModel model;
        model.setRows({{.key = u"d:1"_s, .preview = u"một\nhai"_s, .previewSender = u"Ánh"_s},
                       {.key = u"d:2"_s, .preview = u"x"_s, .previewOutgoing = true},
                       {.key = u"g:3"_s, .preview = u"x"_s, .previewSender = u"Quang"_s},
                       {.key = u"g:4"_s, .preview = u"x"_s}});
        QCOMPARE(keys(model, ConversationModel::PreviewRole),
                 QStringList({u"một hai"_s, u"Bạn: x"_s, u"Quang: x"_s, u"x"_s}));
    }

    void contactsAreFoundWithoutAccents()
    {
        ContactModel model;
        QAbstractItemModelTester tester(&model);
        model.setContacts({{u"d:1"_s, u"Đỗ Ngọc Ánh"_s}, {u"d:2"_s, u"Lê Phượng"_s}, {u"g:3"_s, u"Nhóm Đi Phượt"_s}});
        const auto found = [&](const QString &text) {
            model.setFilter(text);
            return keys(model, ContactModel::KeyRole);
        };
        QCOMPARE(found(u"phuo"_s), QStringList({u"d:2"_s, u"g:3"_s}));
        QCOMPARE(found(u"ANH do"_s), QStringList({u"d:1"_s}));
        QCOMPARE(found(u"đi"_s), QStringList({u"g:3"_s}));
        QCOMPARE(found(u"xyz"_s), QStringList());
        QCOMPARE(model.nameOf(u"d:1"_s), u"Đỗ Ngọc Ánh"_s); // Whatever is filtered.
        QCOMPARE(found({}).size(), 3);
    }

    void theTitleFollowsARename()
    {
        ConversationModel model;
        model.setRows({{.key = u"d:1"_s, .title = u"Ánh"_s}});
        QSignalSpy updated(&model, &ConversationModel::updated);
        const int before = model.revision();
        model.setRows({{.key = u"d:1"_s, .title = u"Ánh (cơ quan)"_s}});
        QCOMPARE(updated.size(), 1);
        QVERIFY(model.revision() != before);
        QCOMPARE(model.titleOf(u"d:1"_s), u"Ánh (cơ quan)"_s);
    }

    void initialsAreWholeCharacters_data()
    {
        QTest::addColumn<QString>("name");
        QTest::addColumn<QString>("initial");
        QTest::newRow("plain") << u"ánh"_s << u"Á"_s;
        QTest::newRow("spaces") << u"  đỗ"_s << u"Đ"_s;
        QTest::newRow("decomposed") << u"a\u0301nh"_s << u"A\u0301"_s;
        QTest::newRow("emoji first") << u"🌸 Hoa"_s << u"H"_s;
        QTest::newRow("only emoji") << u"👨‍👩‍👧🌸"_s << u"👨‍👩‍👧"_s;
        QTest::newRow("digit") << u"7up"_s << u"7"_s;
        QTest::newRow("empty") << QString() << QString();
    }

    void initialsAreWholeCharacters()
    {
        QFETCH(QString, name);
        QFETCH(QString, initial);
        QCOMPARE(Names::initial(name), initial);
        QVERIFY(Names::tint(name, 6) >= 0 && Names::tint(name, 6) < 6);
    }

    void switchConversationShowsOnlyNewRows()
    {
        const auto core = CoreClient::demo(4, 500);
        MessageModel model(core.get());
        QAbstractItemModelTester tester(&model);
        model.setAccount(core->accounts().first().id);
        model.setConversationKey(u"d:0"_s);
        QTRY_COMPARE(model.rowCount(), 50);
        const auto before = keys(model, MessageModel::BodyRole);

        model.setConversationKey(u"g:3"_s);

        QCOMPARE(model.rowCount(), 0); // Nothing of the old conversation under the new title.
        QTRY_COMPARE(model.rowCount(), 50);
        QVERIFY(keys(model, MessageModel::BodyRole) != before);
        const auto newest = core->messageWindow(model.account(), u"g:3"_s).last();
        QCOMPARE(model.index(0).data(MessageModel::BodyRole), newest.body);
    }

    void returningToAConversationShowsItAgain()
    {
        const auto core = CoreClient::demo(4, 500);
        MessageModel model(core.get());
        model.setAccount(core->accounts().first().id);
        for (const QString &key : {u"d:0"_s, u"d:1"_s, u"d:0"_s}) {
            model.setConversationKey(key);
            QTRY_COMPARE(model.rowCount(), 50);
        }
    }

    void loadsWalkTheConversationBothWays()
    {
        const auto core = CoreClient::demo(1, 300);
        MessageModel model(core.get());
        model.setAccount(core->accounts().first().id);
        model.setConversationKey(u"d:0"_s);
        QTRY_COMPARE(model.rowCount(), 50);

        model.loadOlder();
        model.loadOlder(); // Ignored: the first one has not been answered yet.
        QTRY_COMPARE(model.rowCount(), 100);
        QTest::qWait(20);
        QCOMPARE(model.rowCount(), 100);

        const auto oldest = [&] {
            return model.index(model.rowCount() - 1).data(MessageModel::LocalIdRole).toLongLong();
        };
        while (oldest() > 0) {
            const qint64 before = oldest();
            model.loadOlder();
            QTRY_VERIFY(oldest() < before);
        }
        model.loadOlder(); // At the first message this must not block later loads.
        QTest::qWait(20);
        model.loadNewer();
        QTRY_VERIFY(oldest() > 0);
    }

    void conversationModelFollowsAccount()
    {
        const auto core = CoreClient::demo(20, 5);
        ConversationModel model(core.get());
        QCOMPARE(model.rowCount(), 0);

        model.setAccount(core->accounts().first().id);

        QCOMPARE(model.rowCount(), 20);
        QCOMPARE(model.index(0).data(ConversationModel::KeyRole), u"d:0"_s);
    }

    void modelsSurviveTheirCore()
    {
        auto core = CoreClient::demo(2, 5);
        MessageModel model(core.get());
        model.setAccount(core->accounts().first().id);
        core.reset();

        model.setConversationKey(u"d:0"_s);
        model.loadOlder();
        QCOMPARE(model.rowCount(), 0);
    }

    void listTimeIsRelativeToNow()
    {
        const QDateTime now(QDate(2026, 1, 1), QTime(0, 30));
        const auto ms = [](int y, int m, int d, int h, int min) {
            return QDateTime(QDate(y, m, d), QTime(h, min)).toMSecsSinceEpoch();
        };
        QCOMPARE(listTime(ms(2026, 1, 1, 0, 5), now), u"00:05"_s);
        QCOMPARE(listTime(ms(2025, 12, 31, 23, 59), now), u"Hôm qua"_s);
        QCOMPARE(listTime(ms(2025, 12, 30, 12, 0), now), u"30/12/2025"_s);
        QCOMPARE(listTime(ms(2026, 1, 5, 0, 0), QDateTime(QDate(2026, 3, 1), QTime(9, 0))), u"05/01"_s);
        QCOMPARE(listTime(0, now), QString());
        QCOMPARE(messageTime(ms(2026, 1, 1, 7, 9)), u"07:09"_s);
        QCOMPARE(dayText(ms(2026, 1, 1, 0, 5), now), u"Hôm nay"_s);
        QCOMPARE(dayText(ms(2025, 12, 31, 23, 59), now), u"Hôm qua"_s);
        QCOMPARE(dayText(ms(2025, 12, 28, 12, 0), now), u"Chủ Nhật, 28/12/2025"_s);
    }
};

QTEST_GUILESS_MAIN(ModelsTest)
#include "tst_models.moc"
