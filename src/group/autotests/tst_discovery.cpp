// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/discoverybackend.h"
#include "group/discoveryrecord.h"
#include "group/groupadvertiser.h"
#include "group/groupbrowser.h"

#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Discovery;
using namespace Qt::StringLiterals;

namespace
{
class FakePublisher : public DiscoveryPublisher
{
public:
    void publish(const QString &name, quint16 newPort, const TxtMap &newTxt) override
    {
        instance = name;
        port = newPort;
        txt = newTxt;
        active = true;
        ++publishCount;
    }
    void setText(const TxtMap &newTxt) override
    {
        txt = newTxt;
        ++textCount;
    }
    void stop() override { active = false; }
    void fail() { Q_EMIT published(false); }

    QString instance;
    quint16 port = 0;
    TxtMap txt;
    bool active = false;
    int publishCount = 0;
    int textCount = 0;
};

class FakeBrowserBackend : public DiscoveryBrowserBackend
{
public:
    bool start() override { return available; }
    void stop() override {}
    void add(const DiscoveredService &service) { Q_EMIT serviceResolved(service); }
    void remove(const QString &key) { Q_EMIT serviceRemoved(key); }
    bool available = true;
};

const QByteArray ownHash(32, 'a');
const QByteArray otherHash(32, 'b');

DiscoveredService makeService(const QString &key, const GroupRecord &record, quint16 port = 4000)
{
    DiscoveredService service;
    service.key = key;
    service.hostName = QStringLiteral("host-") + key + QStringLiteral(".local");
    service.addresses = {QHostAddress(QStringLiteral("192.168.1.20"))};
    service.port = port;
    service.txt = *toTxt(record);
    return service;
}

GroupRecord makeRecord(const QByteArray &hash = ownHash, const QByteArray &id = QByteArray(16, '1'))
{
    GroupRecord record;
    record.name = QStringLiteral("Kitchen");
    record.serverHash = hash;
    record.groupId = id;
    record.memberCount = 2;
    return record;
}
} // namespace

class TestDiscovery : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void sanitize_data()
    {
        QTest::addColumn<QString>("input");
        QTest::addColumn<QString>("expected");

        QTest::newRow("plain") << "Kitchen" << "Kitchen";
        QTest::newRow("trim") << "  Kitchen \t" << "Kitchen";
        QTest::newRow("control") << QStringLiteral("Kit\nchen\x01\x7f") << "Kitchen";
        QTest::newRow("bidi") << QStringLiteral("Kit") + QChar(0x202E) + QStringLiteral("chen") << "Kitchen";
        QTest::newRow("line separator") << QStringLiteral("Kit") + QChar(0x2028) + QStringLiteral("chen") << "Kitchen";
        QTest::newRow("empty") << "" << "";
        QTest::newRow("only control") << QStringLiteral("\n\t") << "";
        QTest::newRow("unicode") << QString::fromUtf8("Küche 🎵") << QString::fromUtf8("Küche 🎵");
        QTest::newRow("long ascii") << QString(400, QLatin1Char('x')) << QString(maxNameBytes, QLatin1Char('x'));
    }

    void sanitize()
    {
        QFETCH(QString, input);
        QFETCH(QString, expected);
        QCOMPARE(sanitizeGroupName(input), expected);
    }

    void sanitizeNeverCutsCharacter()
    {
        // 2-byte characters: 250 bytes allow 125 of them. 4-byte emoji: 62 of them (248 bytes).
        QCOMPARE(sanitizeGroupName(QString(200, QChar(0x00FC))).toUtf8().size(), maxNameBytes);
        const QString emoji = sanitizeGroupName(QString::fromUcs4(std::u32string(100, U'\U0001F3B5').data(), 100));
        QCOMPARE(emoji.toUtf8().size(), 248);
        QCOMPARE(emoji.toUcs4().size(), 62);
    }

    void txtRoundTrip()
    {
        GroupRecord record = makeRecord();
        record.locked = true;
        const auto txt = toTxt(record);
        QVERIFY(txt);
        QCOMPARE(txt->value(QStringLiteral("v")), QByteArray("1"));
        QCOMPARE(txt->value(QStringLiteral("n")), QByteArray("2"));
        QCOMPARE(txt->value(QStringLiteral("locked")), QByteArray("1"));
        const auto back = fromTxt(*txt);
        QVERIFY(back);
        QCOMPARE(back->name, record.name);
        QCOMPARE(back->serverHash, record.serverHash);
        QCOMPARE(back->groupId, record.groupId);
        QCOMPARE(back->memberCount, 2);
        QVERIFY(back->locked);
    }

    void txtEntryLimit()
    {
        GroupRecord record = makeRecord();
        record.name = QString(1000, QLatin1Char('x'));
        const auto txt = toTxt(record);
        QVERIFY(txt);
        for (auto it = txt->constBegin(); it != txt->constEnd(); ++it) {
            QVERIFY(it.key().toUtf8().size() + 1 + it.value().size() <= maxEntryBytes);
        }
        // A hash that is too long for one entry makes the record invalid.
        record.serverHash = QByteArray(200, 'h');
        QVERIFY(!toTxt(record));
    }

    void txtParseInvalid_data()
    {
        QTest::addColumn<QString>("key");

        QTest::newRow("no v") << "v";
        QTest::newRow("no name") << "name";
        QTest::newRow("no sh") << "sh";
        QTest::newRow("no id") << "id";
        QTest::newRow("no n") << "n";
        QTest::newRow("no locked") << "locked";
    }

    void txtParseInvalid()
    {
        QFETCH(QString, key);
        auto txt = *toTxt(makeRecord());
        txt.remove(key);
        QVERIFY(!fromTxt(txt));
    }

    void txtParseBadNumber()
    {
        auto txt = *toTxt(makeRecord());
        txt.insert(QStringLiteral("n"), "many");
        QVERIFY(!fromTxt(txt));
    }

    void txtParseOtherVersionNeedsOnlyV()
    {
        TxtMap txt;
        txt.insert(QStringLiteral("v"), "7");
        const auto record = fromTxt(txt);
        QVERIFY(record);
        QCOMPARE(record->version, 7);
    }

    void advertiserPublishes()
    {
        FakePublisher publisher;
        GroupAdvertiser advertiser(&publisher);
        QVERIFY(advertiser.start({QByteArray(16, '\x0a'), ownHash, QStringLiteral("Kit\nchen")}, 4321));
        QVERIFY(advertiser.isActive());
        QVERIFY(publisher.active);
        QCOMPARE(publisher.port, quint16(4321));
        QCOMPARE(publisher.instance, QStringLiteral("araeplay-0a0a0a0a"));
        QCOMPARE(publisher.txt.value(QStringLiteral("name")), QByteArray("Kitchen"));
        QCOMPARE(publisher.txt.value(QStringLiteral("n")), QByteArray("0"));
        QCOMPARE(publisher.txt.value(QStringLiteral("sh")), ownHash.toHex());
        // Only these keys exist. No key can hold a join key.
        QCOMPARE(publisher.txt.keys(), (QStringList{u"id"_s, u"locked"_s, u"n"_s, u"name"_s, u"sh"_s, u"v"_s}));
    }

    void advertiserUpdates()
    {
        FakePublisher publisher;
        GroupAdvertiser advertiser(&publisher);
        QVERIFY(advertiser.start({QByteArray(16, '\x0a'), ownHash, QStringLiteral("Kitchen")}, 4321));
        advertiser.setMemberCount(3);
        QCOMPARE(publisher.txt.value(QStringLiteral("n")), QByteArray("3"));
        advertiser.setGroupName(QStringLiteral("Den\t"));
        QCOMPARE(publisher.txt.value(QStringLiteral("name")), QByteArray("Den"));
        advertiser.setLocked(true);
        QCOMPARE(publisher.txt.value(QStringLiteral("locked")), QByteArray("1"));
        const int count = publisher.textCount;
        advertiser.setMemberCount(3);
        advertiser.setGroupName(QStringLiteral("Den"));
        QCOMPARE(publisher.textCount, count);
    }

    void advertiserStop()
    {
        FakePublisher publisher;
        GroupAdvertiser advertiser(&publisher);
        QVERIFY(advertiser.start({QByteArray(16, '\x0a'), ownHash, QStringLiteral("Kitchen")}, 4321));
        advertiser.stop();
        QVERIFY(!advertiser.isActive());
        QVERIFY(!publisher.active);
        advertiser.setMemberCount(5);
        QCOMPARE(publisher.textCount, 0);
    }

    void advertiserRejectsLongHash()
    {
        FakePublisher publisher;
        GroupAdvertiser advertiser(&publisher);
        QVERIFY(!advertiser.start({QByteArray(16, '\x0a'), QByteArray(200, 'h'), QStringLiteral("Kitchen")}, 4321));
        QVERIFY(!advertiser.isActive());
        QCOMPARE(publisher.publishCount, 0);
    }

    void advertiserError()
    {
        FakePublisher publisher;
        GroupAdvertiser advertiser(&publisher);
        QSignalSpy errors(&advertiser, &GroupAdvertiser::errorOccurred);
        QVERIFY(advertiser.start({QByteArray(16, '\x0a'), ownHash, QStringLiteral("Kitchen")}, 4321));
        publisher.fail();
        QCOMPARE(errors.count(), 1);
        QVERIFY(!advertiser.isActive());
    }

    void browserAddChangeRemove()
    {
        FakeBrowserBackend backend;
        GroupBrowser browser(&backend);
        browser.setServerHash(ownHash);
        QSignalSpy inserted(&browser, &QAbstractItemModel::rowsInserted);
        QSignalSpy changed(&browser, &QAbstractItemModel::dataChanged);
        QSignalSpy removed(&browser, &QAbstractItemModel::rowsRemoved);

        backend.add(makeService(QStringLiteral("a"), makeRecord(), 4001));
        QCOMPARE(browser.rowCount(), 1);
        QCOMPARE(inserted.count(), 1);
        const QModelIndex row = browser.index(0);
        QCOMPARE(row.data(GroupBrowser::GroupNameRole).toString(), QStringLiteral("Kitchen"));
        QCOMPARE(row.data(GroupBrowser::HostNameRole).toString(), QStringLiteral("host-a.local"));
        QCOMPARE(row.data(GroupBrowser::AddressesRole).toStringList(), QStringList{u"192.168.1.20"_s});
        QCOMPARE(row.data(GroupBrowser::PortRole).toInt(), 4001);
        QCOMPARE(row.data(GroupBrowser::MemberCountRole).toInt(), 2);
        QCOMPARE(row.data(GroupBrowser::ProtocolVersionRole).toInt(), 1);
        QVERIFY(row.data(GroupBrowser::ServerMatchesRole).toBool());
        QVERIFY(row.data(GroupBrowser::JoinableRole).toBool());

        GroupRecord more = makeRecord();
        more.memberCount = 5;
        backend.add(makeService(QStringLiteral("a"), more, 4001));
        QCOMPARE(browser.rowCount(), 1);
        QCOMPARE(changed.count(), 1);
        QCOMPARE(browser.index(0).data(GroupBrowser::MemberCountRole).toInt(), 5);

        // The same data again is not a change.
        backend.add(makeService(QStringLiteral("a"), more, 4001));
        QCOMPARE(changed.count(), 1);

        backend.add(makeService(QStringLiteral("b"), makeRecord(ownHash, QByteArray(16, '2'))));
        QCOMPARE(browser.rowCount(), 2);

        backend.remove(QStringLiteral("a"));
        QCOMPARE(removed.count(), 1);
        QCOMPARE(browser.rowCount(), 1);
        QCOMPARE(browser.index(0).data(GroupBrowser::HostNameRole).toString(), QStringLiteral("host-b.local"));

        backend.remove(QStringLiteral("unknown"));
        QCOMPARE(browser.rowCount(), 1);
    }

    void browserServerHash()
    {
        FakeBrowserBackend backend;
        GroupBrowser browser(&backend);
        browser.setServerHash(ownHash);
        backend.add(makeService(QStringLiteral("a"), makeRecord(otherHash)));
        const QModelIndex row = browser.index(0);
        QVERIFY(!row.data(GroupBrowser::ServerMatchesRole).toBool());
        QVERIFY(!row.data(GroupBrowser::JoinableRole).toBool());
        QCOMPARE(row.data(GroupBrowser::AvailabilityRole).value<GroupBrowser::Availability>(),
                 GroupBrowser::Availability::OtherServer);

        QSignalSpy changed(&browser, &QAbstractItemModel::dataChanged);
        browser.setServerHash(otherHash);
        QCOMPARE(changed.count(), 1);
        QVERIFY(row.data(GroupBrowser::JoinableRole).toBool());
    }

    void browserWithoutOwnHashJoinsNothing()
    {
        FakeBrowserBackend backend;
        GroupBrowser browser(&backend);
        backend.add(makeService(QStringLiteral("a"), makeRecord()));
        QVERIFY(!browser.index(0).data(GroupBrowser::JoinableRole).toBool());
    }

    void browserVersionMismatch()
    {
        FakeBrowserBackend backend;
        GroupBrowser browser(&backend);
        browser.setServerHash(ownHash);
        TxtMap txt;
        txt.insert(QStringLiteral("v"), "2");
        txt.insert(QStringLiteral("name"), "Future");
        txt.insert(QStringLiteral("sh"), ownHash.toHex());
        DiscoveredService service;
        service.key = QStringLiteral("f");
        service.hostName = QStringLiteral("future.local");
        service.port = 5000;
        service.txt = txt;
        backend.add(service);
        QCOMPARE(browser.rowCount(), 1);
        const QModelIndex row = browser.index(0);
        QCOMPARE(row.data(GroupBrowser::ProtocolVersionRole).toInt(), 2);
        QVERIFY(!row.data(GroupBrowser::JoinableRole).toBool());
        QCOMPARE(row.data(GroupBrowser::AvailabilityRole).value<GroupBrowser::Availability>(),
                 GroupBrowser::Availability::VersionMismatch);
    }

    void browserLocked()
    {
        FakeBrowserBackend backend;
        GroupBrowser browser(&backend);
        browser.setServerHash(ownHash);
        GroupRecord record = makeRecord();
        record.locked = true;
        backend.add(makeService(QStringLiteral("a"), record));
        QCOMPARE(browser.index(0).data(GroupBrowser::AvailabilityRole).value<GroupBrowser::Availability>(),
                 GroupBrowser::Availability::Locked);
    }

    void browserInvalidRecordIsDropped()
    {
        FakeBrowserBackend backend;
        GroupBrowser browser(&backend);
        browser.setServerHash(ownHash);
        backend.add(makeService(QStringLiteral("a"), makeRecord()));
        QCOMPARE(browser.rowCount(), 1);
        DiscoveredService broken = makeService(QStringLiteral("a"), makeRecord());
        broken.txt.remove(QStringLiteral("v"));
        backend.add(broken);
        QCOMPARE(browser.rowCount(), 0);
    }

    void browserIgnoresOwnAdvertisement()
    {
        FakeBrowserBackend backend;
        GroupBrowser browser(&backend);
        browser.setServerHash(ownHash);
        browser.setOwnGroupId(QByteArray(16, '1'));
        backend.add(makeService(QStringLiteral("own"), makeRecord(ownHash, QByteArray(16, '1'))));
        QCOMPARE(browser.rowCount(), 0);
        backend.add(makeService(QStringLiteral("other"), makeRecord(ownHash, QByteArray(16, '2'))));
        QCOMPARE(browser.rowCount(), 1);

        // The own ID changes. The group with the new own ID leaves the list. The other one comes back.
        browser.setOwnGroupId(QByteArray(16, '2'));
        QCOMPARE(browser.rowCount(), 1);
        QCOMPARE(browser.index(0).data(GroupBrowser::HostNameRole).toString(), QStringLiteral("host-own.local"));
        browser.setOwnGroupId({});
        QCOMPARE(browser.rowCount(), 2);
    }

    void browserStartWithoutDaemon()
    {
        FakeBrowserBackend backend;
        backend.available = false;
        GroupBrowser browser(&backend);
        QVERIFY(!browser.start());
    }

    void browserStopClearsList()
    {
        FakeBrowserBackend backend;
        GroupBrowser browser(&backend);
        backend.add(makeService(QStringLiteral("a"), makeRecord()));
        browser.stop();
        QCOMPARE(browser.rowCount(), 0);
    }
};

QTEST_GUILESS_MAIN(TestDiscovery)
#include "tst_discovery.moc"
