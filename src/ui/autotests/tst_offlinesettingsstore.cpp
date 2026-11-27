// SPDX-License-Identifier: GPL-3.0-or-later
// The port of tst_offlinesettingsstore to Rust::AppSettings and Shim::RustOfflineSettingsStore, and the texts of its shim.
#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "ui/shim/offlinecontrollerparts.h"
#include "ui/shim/rustofflinesettingsstore.h"

#include <KLocalizedString>

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>

using namespace Flutterplay;

class TestOfflineSettingsStoreRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_dir;

    static void initSettings(Rust::AppSettings &settings, const QString &file)
    {
        settings.setConfigPath(file);
        settings.load();
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_dir.isValid());
        qputenv("XDG_CONFIG_HOME", m_dir.path().toUtf8());
    }

    void theStoreGivesTheDefaultsForNewSettings()
    {
        Rust::AppSettings settings;
        initSettings(settings, m_dir.filePath(QStringLiteral("rc-defaults")));
        const Shim::RustOfflineSettingsStore store(&settings);
        QVERIFY(store.storageDirectory().isEmpty());
        QCOMPARE(store.qualityKey(), QStringLiteral("original"));
        QVERIFY(!store.storageChosen());
    }

    void theStoreWritesTheValuesToTheSettings()
    {
        const QString file = m_dir.filePath(QStringLiteral("rc-writes"));
        Rust::AppSettings settings;
        initSettings(settings, file);
        Shim::RustOfflineSettingsStore store(&settings);
        QSignalSpy changed(&settings, &Rust::AppSettings::offlineSettingsChanged);
        store.store(QStringLiteral("/data/offline/"), QStringLiteral("opus@192"), true);
        QCOMPARE(changed.count(), 1);
        QCOMPARE(settings.offlineStorageDirectory(), QStringLiteral("/data/offline"));
        QCOMPARE(store.storageDirectory(), QStringLiteral("/data/offline"));
        QCOMPARE(store.qualityKey(), QStringLiteral("opus@192"));
        QVERIFY(store.storageChosen());
        store.store(QStringLiteral("/data/offline"), QStringLiteral("opus@192"), true); // The same values are no change.
        QCOMPARE(changed.count(), 1);

        Rust::AppSettings reloaded;
        initSettings(reloaded, file);
        const Shim::RustOfflineSettingsStore reloadedStore(&reloaded);
        QCOMPARE(reloadedStore.storageDirectory(), QStringLiteral("/data/offline"));
        QCOMPARE(reloadedStore.qualityKey(), QStringLiteral("opus@192"));
        QVERIFY(reloadedStore.storageChosen());
    }

    void aValueThatIsNotAllowedGivesTheDefault()
    {
        Rust::AppSettings settings;
        initSettings(settings, m_dir.filePath(QStringLiteral("rc-invalid")));
        Shim::RustOfflineSettingsStore store(&settings);
        store.store(QStringLiteral("relative/folder"), QStringLiteral("flac@999"), true);
        QVERIFY(store.storageDirectory().isEmpty());
        QCOMPARE(store.qualityKey(), QStringLiteral("original"));
        QVERIFY(store.storageChosen());
    }

    void aStoreWithoutSettingsGivesTheDefaultsAndStoresNothing()
    {
        auto settings = std::make_unique<Rust::AppSettings>();
        initSettings(*settings, m_dir.filePath(QStringLiteral("rc-without")));
        Shim::RustOfflineSettingsStore store(settings.get());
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

QTEST_GUILESS_MAIN(TestOfflineSettingsStoreRs)
#include "tst_offlinesettingsstore.moc"
