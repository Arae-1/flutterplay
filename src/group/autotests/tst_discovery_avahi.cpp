// SPDX-License-Identifier: GPL-3.0-or-later
// This test uses the real mDNS service of the system (Avahi). It skips when the daemon does not run.
#include "group/groupadvertiser.h"
#include "group/groupbrowser.h"
#include "group/groupwire.h"
#include "group/kdnssdbackend.h"

#include <QTest>

using namespace Araeplay;

class TestDiscoveryAvahi : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        if (!KdnssdBrowserBackend::isAvailable()) {
            QSKIP("No mDNS service (avahi-daemon) runs on this machine. The test needs it.");
        }
    }

    void publishBrowseUpdateRemove()
    {
        const QByteArray hash(32, 'a');
        // A random ID keeps this run apart from any other group on the network.
        const QByteArray groupId = GroupWire::randomBytes(16);

        KdnssdPublisher publisher;
        GroupAdvertiser advertiser(&publisher);
        KdnssdBrowserBackend backend;
        GroupBrowser browser(&backend);
        browser.setServerHash(hash);
        QVERIFY(browser.start());

        QVERIFY(advertiser.start({groupId, hash, QStringLiteral("Test group")}, 45678));

        const auto findRow = [&]() -> QModelIndex {
            for (int row = 0; row < browser.rowCount(); ++row) {
                const QModelIndex index = browser.index(row);
                if (index.data(GroupBrowser::PortRole).toInt() == 45678
                    && index.data(GroupBrowser::GroupNameRole).toString() == QStringLiteral("Test group")) {
                    return index;
                }
            }
            return {};
        };
        QTRY_VERIFY_WITH_TIMEOUT(findRow().isValid(), 15000);
        QVERIFY(findRow().data(GroupBrowser::JoinableRole).toBool());
        QCOMPARE(findRow().data(GroupBrowser::MemberCountRole).toInt(), 0);

        advertiser.setMemberCount(3);
        QTRY_COMPARE_WITH_TIMEOUT(findRow().data(GroupBrowser::MemberCountRole).toInt(), 3, 15000);

        advertiser.stop();
        QTRY_VERIFY_WITH_TIMEOUT(!findRow().isValid(), 15000);
    }
};

QTEST_GUILESS_MAIN(TestDiscoveryAvahi)
#include "tst_discovery_avahi.moc"
