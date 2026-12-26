#include "ConversationModel.h"
#include "MessageModel.h"
#include "TimeText.h"

#include <QAbstractItemModelTester>
#include <QRandomGenerator>
#include <QSignalSpy>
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
        QCOMPARE(spies.reset.size() + spies.removed.size() + spies.moved.size() + spies.changed.size(), 0);
    }

    void slidingWindowRemovesOneEndAndInsertsTheOther()
    {
        MessageModel model;
        QAbstractItemModelTester tester(&model);
        model.setRows(messages(100, 299));
        Spies spies(&model);

        model.setRows(messages(50, 249));

        QCOMPARE(model.rowCount(), 200);
        QCOMPARE(spies.removed.size(), 1);
        QCOMPARE(spies.inserted.size(), 1);
        QCOMPARE(spies.reset.size() + spies.moved.size() + spies.changed.size(), 0);
    }

    void switchConversationShowsOnlyNewRows()
    {
        const auto core = CoreClient::demo(4, 500);
        MessageModel model(core.get());
        QAbstractItemModelTester tester(&model);
        model.setAccount(core->accounts().first());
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
        model.setAccount(core->accounts().first());
        for (const QString &key : {u"d:0"_s, u"d:1"_s, u"d:0"_s}) {
            model.setConversationKey(key);
            QTRY_COMPARE(model.rowCount(), 50);
        }
    }

    void loadsWalkTheConversationBothWays()
    {
        const auto core = CoreClient::demo(1, 300);
        MessageModel model(core.get());
        model.setAccount(core->accounts().first());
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

        model.setAccount(core->accounts().first());

        QCOMPARE(model.rowCount(), 20);
        QCOMPARE(model.index(0).data(ConversationModel::KeyRole), u"d:0"_s);
    }

    void modelsSurviveTheirCore()
    {
        auto core = CoreClient::demo(2, 5);
        MessageModel model(core.get());
        model.setAccount(core->accounts().first());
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
    }
};

QTEST_GUILESS_MAIN(ModelsTest)
#include "tst_models.moc"
