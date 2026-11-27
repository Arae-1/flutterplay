// SPDX-License-Identifier: GPL-3.0-or-later
// The test of the Rust list model GroupBrowser (crate flutterplay_desktop, module group_browser). The core sends the list of the groups
// as Update::GroupsFound. The test sends the same update with the hook group_feed_found. The cases check that the model changes its rows
// in place (insert, remove, dataChanged), like the C++ class, the roles, and the contract.
#include "flutterplay_desktop/src/group_browser.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <QAbstractItemModelTester>
#include <QCoreApplication>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTest>

using namespace Flutterplay;

namespace
{
/// One row of the hook group_feed_found.
::rust::String groupRow(const char *key, const char *name, int members, int status = 0, const char *host = "host")
{
    return ::rust::String(QStringLiteral("%1|%2|%3|192.168.1.5;fe80::1|4000|%4|%5|1")
                            .arg(QLatin1String(key), QLatin1String(name), QLatin1String(host))
                            .arg(members)
                            .arg(status)
                            .toStdString());
}

void feed(std::initializer_list<::rust::String> rows)
{
    ::rust::Vec<::rust::String> list;
    for (const ::rust::String &item : rows) {
        list.push_back(item);
    }
    Testing::group_feed_found(std::move(list));
    QCoreApplication::processEvents();
}

QString nameAt(Rust::GroupBrowser &model, int row)
{
    return model.data(model.index(row, 0), model.roleNames().key("groupName")).toString();
}
} // namespace

class TestGroupBrowserRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void anEmptyBrowserHasNoRows()
    {
        Rust::GroupBrowser model;
        QAbstractItemModelTester tester(&model);
        QCOMPARE(model.rowCount(QModelIndex()), 0);
        QVERIFY(!model.data(model.index(0, 0), Qt::DisplayRole).isValid());
    }

    void aNewGroupIsAnInsertAtTheEnd()
    {
        Rust::GroupBrowser model;
        QAbstractItemModelTester tester(&model);
        QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy reset(&model, &QAbstractItemModel::modelReset);
        feed({groupRow("a", "Alpha", 1)});
        feed({groupRow("a", "Alpha", 1), groupRow("b", "Beta", 2)});
        QCOMPARE(model.rowCount(QModelIndex()), 2);
        QCOMPARE(inserted.size(), 2);
        QCOMPARE(inserted.last().at(1).toInt(), 1);
        QCOMPARE(reset.size(), 0);
        QCOMPARE(nameAt(model, 0), QStringLiteral("Alpha"));
        QCOMPARE(nameAt(model, 1), QStringLiteral("Beta"));
    }

    void aGroupWithNewDataIsAChangeOfItsRow()
    {
        Rust::GroupBrowser model;
        QAbstractItemModelTester tester(&model);
        feed({groupRow("a", "Alpha", 1), groupRow("b", "Beta", 2)});
        QSignalSpy changed(&model, &QAbstractItemModel::dataChanged);
        QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
        feed({groupRow("a", "Alpha", 1), groupRow("b", "Beta", 3)});
        QCOMPARE(changed.size(), 1);
        QCOMPARE(model.index(1, 0), changed.first().at(0).toModelIndex());
        QCOMPARE(inserted.size() + removed.size(), 0);
        QCOMPARE(model.data(model.index(1, 0), model.roleNames().key("memberCount")).toInt(), 3);
        // The same list again changes nothing.
        feed({groupRow("a", "Alpha", 1), groupRow("b", "Beta", 3)});
        QCOMPARE(changed.size(), 1);
    }

    void aGroupThatWentAwayIsARemoval()
    {
        Rust::GroupBrowser model;
        QAbstractItemModelTester tester(&model);
        feed({groupRow("a", "Alpha", 1), groupRow("b", "Beta", 2), groupRow("c", "Gamma", 3)});
        QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy reset(&model, &QAbstractItemModel::modelReset);
        feed({groupRow("a", "Alpha", 1), groupRow("c", "Gamma", 3)});
        QCOMPARE(removed.size(), 1);
        QCOMPARE(removed.first().at(1).toInt(), 1);
        QCOMPARE(reset.size(), 0);
        QCOMPARE(model.rowCount(QModelIndex()), 2);
        QCOMPARE(nameAt(model, 1), QStringLiteral("Gamma"));
        // A stop of the search gives an empty list.
        feed({});
        QCOMPARE(model.rowCount(QModelIndex()), 0);
    }

    void theRolesOfARow()
    {
        Rust::GroupBrowser model;
        QAbstractItemModelTester tester(&model);
        feed({groupRow("a", "Alpha", 3, 0, "alpha-host"), groupRow("b", "Beta", 1, 1), groupRow("c", "Gamma", 2, 2)});
        const QHash<int, QByteArray> roles = model.roleNames();
        const QModelIndex first = model.index(0, 0);
        QCOMPARE(model.data(first, Qt::DisplayRole).toString(), QStringLiteral("Alpha"));
        QCOMPARE(model.data(first, roles.key("hostName")).toString(), QStringLiteral("alpha-host"));
        QCOMPARE(model.data(first, roles.key("addresses")).toStringList(), (QStringList{QStringLiteral("192.168.1.5"), QStringLiteral("fe80::1")}));
        QCOMPARE(model.data(first, roles.key("port")).toInt(), 4000);
        QCOMPARE(model.data(first, roles.key("memberCount")).toInt(), 3);
        QCOMPARE(model.data(first, roles.key("protocolVersion")).toInt(), 1);
        QCOMPARE(model.data(first, roles.key("availability")).toInt(), 0);
        QCOMPARE(model.data(first, roles.key("joinable")).toBool(), true);
        QCOMPARE(model.data(model.index(1, 0), roles.key("availability")).toInt(), int(GroupBrowserEnums::Availability::VersionMismatch));
        QCOMPARE(model.data(model.index(1, 0), roles.key("joinable")).toBool(), false);
        QCOMPARE(model.data(model.index(2, 0), roles.key("availability")).toInt(), int(GroupBrowserEnums::Availability::Locked));
        QCOMPARE(model.data(model.index(2, 0), roles.key("joinable")).toBool(), false);
        QCOMPARE(roles.key("groupName"), 257);
        QCOMPARE(roles.key("joinable"), 264);
    }

    /// The Rust object has the contract of the C++ class (GroupBrowser.json: the enum and the roles).
    void theContractOfGroupBrowserStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/GroupBrowser.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "GroupBrowser.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        // The roles of the rows are checked by tst_qmlcontract and by the case theRolesOfARow.
        golden.remove(QStringLiteral("roles"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText =
            QJsonDocument(Testing::dumpContract(Rust::GroupBrowser::staticMetaObject, &GroupBrowserEnums::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestGroupBrowserRs)
#include "tst_groupbrowser.moc"
