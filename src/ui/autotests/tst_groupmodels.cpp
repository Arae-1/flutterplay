// SPDX-License-Identifier: GPL-3.0-or-later
// The test of the three Rust list models of a group: GroupMembersModel, GroupQueueModel, and GroupSuggestionsModel (crate flutterplay_desktop).
// The C++ classes had no test of their own (tst_groupglue and tst_uigroup used them). The models take the state of the group from the core.
// The test sends the state with the hook group_feed_lists of testing.rs. Like the C++ classes, a model resets when what its roles
// show changed, and for no other change.
#include "flutterplay_desktop/src/group_members_model.cxxqt.h"
#include "flutterplay_desktop/src/group_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/group_suggestions_model.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/metaobjectdump.h"

#include <QAbstractItemModelTester>
#include <QCoreApplication>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTest>

#include <string>

using namespace Flutterplay;

namespace
{
::rust::Vec<::rust::String> list(std::initializer_list<const char *> rows)
{
    ::rust::Vec<::rust::String> result;
    for (const char *row : rows) {
        result.push_back(::rust::String(row));
    }
    return result;
}

/// Send the state with the three lists and run the event loop once, so that the models have taken it.
void feed(unsigned selfId,
          unsigned long long current,
          unsigned long long upcoming,
          std::initializer_list<const char *> members,
          std::initializer_list<const char *> queue,
          std::initializer_list<const char *> suggestions)
{
    Testing::group_feed_lists(selfId, current, upcoming, list(members), list(queue), list(suggestions));
    QCoreApplication::processEvents();
}

const std::initializer_list<const char *> twoMembers{"0|Host", "2|Sam"};
const std::initializer_list<const char *> twoItems{"11|a|Title a|Artist|Album|Host|180000", "12|b|Title b|Artist b|Album b|Sam|0"};
const std::initializer_list<const char *> twoSuggestions{"5|2|Sam|c|Title c|Artist c|Album c", "6|3|Kim|d|Title d|Artist d|Album d"};

QVariant roleOf(QAbstractItemModel &model, int row, const char *name)
{
    return model.data(model.index(row, 0), model.roleNames().key(name));
}

void compareContract(const QString &name, const QMetaObject &type)
{
    QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/") + name + QStringLiteral(".json"));
    QVERIFY2(file.open(QIODevice::ReadOnly), qPrintable(name));
    QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
    golden.remove(QStringLiteral("qml"));
    // The roles of the rows are checked by the cases of this test and by tst_qmlcontract.
    const QJsonObject roles = golden.take(QStringLiteral("roles")).toObject();
    Q_UNUSED(roles)
    const QByteArray goldenText = QJsonDocument(golden).toJson();
    const QByteArray actualText = QJsonDocument(Testing::dumpContract(type)).toJson();
    QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
}
} // namespace

class TestGroupModelsRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void theMembersAreRowsWithTheirRoles()
    {
        Rust::GroupMembersModel model;
        QAbstractItemModelTester tester(&model);
        QCOMPARE(model.rowCount(QModelIndex()), 0);
        feed(2, 0, 0, twoMembers, {}, {});
        QCOMPARE(model.rowCount(QModelIndex()), 2);
        QCOMPARE(roleOf(model, 0, "memberId").toUInt(), 0u);
        QCOMPARE(roleOf(model, 0, "name").toString(), QStringLiteral("Host"));
        QCOMPARE(roleOf(model, 0, "isHost").toBool(), true);
        QCOMPARE(roleOf(model, 0, "isSelf").toBool(), false);
        QCOMPARE(roleOf(model, 1, "name").toString(), QStringLiteral("Sam"));
        QCOMPARE(roleOf(model, 1, "isHost").toBool(), false);
        QCOMPARE(roleOf(model, 1, "isSelf").toBool(), true);
        QCOMPARE(model.roleNames().key("memberId"), 257);
        QCOMPARE(model.roleNames().key("isSelf"), 260);
    }

    void theQueueIsRowsWithTheirRoles()
    {
        Rust::GroupQueueModel model;
        QAbstractItemModelTester tester(&model);
        feed(0, 11, 12, {}, twoItems, {});
        QCOMPARE(model.rowCount(QModelIndex()), 2);
        QCOMPARE(roleOf(model, 0, "itemId").toULongLong(), 11ull);
        QCOMPARE(roleOf(model, 0, "songId").toString(), QStringLiteral("a"));
        QCOMPARE(roleOf(model, 0, "title").toString(), QStringLiteral("Title a"));
        QCOMPARE(roleOf(model, 0, "artist").toString(), QStringLiteral("Artist"));
        QCOMPARE(roleOf(model, 0, "album").toString(), QStringLiteral("Album"));
        QCOMPARE(roleOf(model, 0, "addedBy").toString(), QStringLiteral("Host"));
        QCOMPARE(roleOf(model, 0, "durationMs").toLongLong(), 180'000);
        QCOMPARE(roleOf(model, 0, "isCurrent").toBool(), true);
        QCOMPARE(roleOf(model, 0, "isUpcoming").toBool(), false);
        QCOMPARE(roleOf(model, 1, "isCurrent").toBool(), false);
        QCOMPARE(roleOf(model, 1, "isUpcoming").toBool(), true);
        QCOMPARE(model.itemIdAt(0), 11ull);
        QCOMPARE(model.itemIdAt(1), 12ull);
        QCOMPARE(model.itemIdAt(2), 0ull);
        QCOMPARE(model.itemIdAt(-1), 0ull);
        QCOMPARE(model.roleNames().key("itemId"), 257);
        QCOMPARE(model.roleNames().key("durationMs"), 265);
    }

    void theSuggestionsAreRowsWithTheirRoles()
    {
        Rust::GroupSuggestionsModel model;
        QAbstractItemModelTester tester(&model);
        feed(2, 0, 0, {}, {}, twoSuggestions);
        QCOMPARE(model.rowCount(QModelIndex()), 2);
        QCOMPARE(roleOf(model, 0, "suggestionId").toULongLong(), 5ull);
        QCOMPARE(roleOf(model, 0, "memberName").toString(), QStringLiteral("Sam"));
        QCOMPARE(roleOf(model, 0, "songId").toString(), QStringLiteral("c"));
        QCOMPARE(roleOf(model, 0, "title").toString(), QStringLiteral("Title c"));
        QCOMPARE(roleOf(model, 0, "artist").toString(), QStringLiteral("Artist c"));
        QCOMPARE(roleOf(model, 0, "album").toString(), QStringLiteral("Album c"));
        QCOMPARE(roleOf(model, 0, "isOwn").toBool(), true);
        QCOMPARE(roleOf(model, 1, "isOwn").toBool(), false);
        QCOMPARE(model.roleNames().key("suggestionId"), 257);
        QCOMPARE(model.roleNames().key("isOwn"), 263);
    }

    void aModelResetsOnlyWhenWhatItShowsChanged()
    {
        Rust::GroupQueueModel queue;
        Rust::GroupMembersModel members;
        QAbstractItemModelTester queueTester(&queue);
        QAbstractItemModelTester membersTester(&members);
        feed(2, 11, 12, twoMembers, twoItems, {});
        QSignalSpy queueReset(&queue, &QAbstractItemModel::modelReset);
        QSignalSpy membersReset(&members, &QAbstractItemModel::modelReset);
        // The same state again changes nothing.
        feed(2, 11, 12, twoMembers, twoItems, {});
        QCOMPARE(queueReset.size(), 0);
        QCOMPARE(membersReset.size(), 0);
        // A new suggestion list changes neither the queue nor the members.
        feed(2, 11, 12, twoMembers, twoItems, twoSuggestions);
        QCOMPARE(queueReset.size(), 0);
        QCOMPARE(membersReset.size(), 0);
        // The current item is part of the queue roles, and not of the members roles.
        feed(2, 12, 0, twoMembers, twoItems, twoSuggestions);
        QCOMPARE(queueReset.size(), 1);
        QCOMPARE(membersReset.size(), 0);
        QCOMPARE(roleOf(queue, 1, "isCurrent").toBool(), true);
        QCOMPARE(roleOf(queue, 1, "isUpcoming").toBool(), false);
        // The own member id is part of the members roles.
        feed(0, 12, 0, twoMembers, twoItems, twoSuggestions);
        QCOMPARE(membersReset.size(), 1);
        QCOMPARE(roleOf(members, 0, "isSelf").toBool(), true);
        // The end of the group empties the models.
        feed(0, 0, 0, {}, {}, {});
        QCOMPARE(queue.rowCount(QModelIndex()), 0);
        QCOMPARE(members.rowCount(QModelIndex()), 0);
    }

    void theContractOfTheModelsStaysTheSame()
    {
        compareContract(QStringLiteral("GroupMembersModel"), Rust::GroupMembersModel::staticMetaObject);
        compareContract(QStringLiteral("GroupQueueModel"), Rust::GroupQueueModel::staticMetaObject);
        compareContract(QStringLiteral("GroupSuggestionsModel"), Rust::GroupSuggestionsModel::staticMetaObject);
    }
};

QTEST_GUILESS_MAIN(TestGroupModelsRs)
#include "tst_groupmodels.moc"
