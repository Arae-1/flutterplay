// SPDX-License-Identifier: GPL-3.0-or-later
// The store of the offline settings (the settings bridge of the Rust object Offline) and the texts of its shim.
#include "ui/glue/appsettings.h"
#include "ui/glue/offlinesettingsstore.h"
#include "ui/shim/offlinecontrollerparts.h"

#include <KLocalizedString>

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>

using namespace Araeplay;

class TestOfflineSettingsStore : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_dir;

    KSharedConfig::Ptr config()
    {
        return KSharedConfig::openConfig(m_dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_dir.isValid());
    }

    void theStoreGivesTheDefaultsForNewSettings()
    {
        AppSettings settings(config());
        const OfflineSettingsStore store(&settings);
        QVERIFY(store.storageDirectory().isEmpty());
        QCOMPARE(store.qualityKey(), QStringLiteral("original"));
        QVERIFY(!store.storageChosen());
    }

    void theStoreWritesTheValuesToTheSettings()
    {
        AppSettings settings(config());
        OfflineSettingsStore store(&settings);
        QSignalSpy changed(&settings, &AppSettings::offlineSettingsChanged);
        store.store(QStringLiteral("/data/offline/"), QStringLiteral("opus@192"), true);
        QCOMPARE(changed.count(), 1);
        QCOMPARE(settings.offlineSettings().storageDirectory, QStringLiteral("/data/offline"));
        QCOMPARE(store.storageDirectory(), QStringLiteral("/data/offline"));
        QCOMPARE(store.qualityKey(), QStringLiteral("opus@192"));
        QVERIFY(store.storageChosen());
        store.store(QStringLiteral("/data/offline"), QStringLiteral("opus@192"), true); // The same values are no change.
        QCOMPARE(changed.count(), 1);
    }

    void aValueThatIsNotAllowedGivesTheDefault()
    {
        AppSettings settings(config());
        OfflineSettingsStore store(&settings);
        store.store(QStringLiteral("relative/folder"), QStringLiteral("flac@999"), true);
        QVERIFY(store.storageDirectory().isEmpty());
        QCOMPARE(store.qualityKey(), QStringLiteral("original"));
        QVERIFY(store.storageChosen());
    }

    void aStoreWithoutSettingsGivesTheDefaultsAndStoresNothing()
    {
        auto settings = std::make_unique<AppSettings>(config());
        OfflineSettingsStore store(settings.get());
        settings.reset();
        QVERIFY(store.storageDirectory().isEmpty());
        QCOMPARE(store.qualityKey(), QStringLiteral("original"));
        QVERIFY(!store.storageChosen());
        store.store(QStringLiteral("/data/offline"), QStringLiteral("original"), true);
        QVERIFY(!store.storageChosen());
    }

    void theTextsOfThePinListFollowThePluralForms()
    {
        QCOMPARE(Shim::kindText(0), QStringLiteral("Song"));
        QCOMPARE(Shim::kindText(1), QStringLiteral("Album"));
        QCOMPARE(Shim::kindText(2), QStringLiteral("Playlist"));
        QCOMPARE(Shim::songCountText(1), QStringLiteral("1 song"));
        QCOMPARE(Shim::songCountText(3), QStringLiteral("3 songs"));
        QCOMPARE(Shim::readyOfText(1, 1), QStringLiteral("1 of 1 song"));
        QCOMPARE(Shim::readyOfText(2, 5), QStringLiteral("2 of 5 songs"));
        QCOMPARE(Shim::failedText(2), QStringLiteral("2 failed"));
        QCOMPARE(Shim::missingText(1), QStringLiteral("1 not on the server any more"));
    }

    void theTextOfAStateIsEmptyWhenNothingIsPinnedAndHasTheReasonWhenFailed()
    {
        QVERIFY(Shim::stateTipText(0, QString()).isEmpty());
        QCOMPARE(Shim::stateTipText(1, QString()), QStringLiteral("Waits for the download"));
        QCOMPARE(Shim::stateTipText(2, QString()), QStringLiteral("Downloading"));
        QCOMPARE(Shim::stateTipText(3, QString()), QStringLiteral("Available offline"));
        QCOMPARE(Shim::stateTipText(4, QString()), QStringLiteral("The download failed"));
        QCOMPARE(Shim::stateTipText(4, QStringLiteral("The disk is full.")), QStringLiteral("The download failed: The disk is full."));
        QCOMPARE(Shim::pinFailedText(QStringLiteral("Blue"), QStringLiteral("No server.")),
                 QStringLiteral("“Blue” cannot be made available offline: No server."));
    }

    void aSizeIsTranslatedWithTheUnitOfTheLocale()
    {
        QVERIFY(Shim::formatBytes(0).contains(QLatin1Char('B')));
        QVERIFY(Shim::formatBytes(3LL * 1024 * 1024 * 1024).contains(QStringLiteral("GiB")));
    }
};

QTEST_GUILESS_MAIN(TestOfflineSettingsStore)
#include "tst_offlinesettingsstore.moc"
