// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinesettings.h"

#include <QTest>

using namespace Araeplay;

class TestOfflineSettings : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void theDefaultQualityIsTheOriginalFile()
    {
        const OfflineQuality quality;
        QVERIFY(quality.isOriginal());
        QCOMPARE(quality.bitRateKbps(), 0);
        QVERIFY(quality.format().isEmpty());
        QCOMPARE(quality.key(), QStringLiteral("original"));
    }

    void aTranscodeNeedsAnAllowedBitRateAndFormat()
    {
        const std::optional<OfflineQuality> quality = OfflineQuality::transcoded(192, QStringLiteral("mp3"));
        QVERIFY(quality);
        QVERIFY(!quality->isOriginal());
        QCOMPARE(quality->key(), QStringLiteral("mp3@192"));

        QVERIFY(!OfflineQuality::transcoded(0, QStringLiteral("mp3")));
        QVERIFY(!OfflineQuality::transcoded(100, QStringLiteral("mp3")));
        QVERIFY(!OfflineQuality::transcoded(192, QStringLiteral("flac")));
        QVERIFY(!OfflineQuality::transcoded(192, QString()));
        for (const int bitRate : OfflineQuality::allowedBitRates()) {
            for (const QString &format : OfflineQuality::allowedFormats()) {
                QVERIFY(OfflineQuality::transcoded(bitRate, format));
            }
        }
    }

    void aKeyGivesTheSameQualityBack()
    {
        QVERIFY(OfflineQuality::fromKey(QStringLiteral("original"))->isOriginal());
        for (const int bitRate : OfflineQuality::allowedBitRates()) {
            for (const QString &format : OfflineQuality::allowedFormats()) {
                const OfflineQuality quality = *OfflineQuality::transcoded(bitRate, format);
                QCOMPARE(OfflineQuality::fromKey(quality.key()), std::optional<OfflineQuality>(quality));
            }
        }
    }

    void aKeyThatIsNotValidGivesNothing_data()
    {
        QTest::addColumn<QString>("key");
        for (const char *key : {"", "Original", "mp3", "mp3@", "@192", "mp3@abc", "mp3@0192", "mp3@100", "wav@192", "mp3@192 ", "mp3@192@192"}) {
            QTest::newRow(key) << QString::fromLatin1(key);
        }
    }
    void aKeyThatIsNotValidGivesNothing()
    {
        QFETCH(QString, key);
        QVERIFY(!OfflineQuality::fromKey(key));
    }

    void theDefaultDirectoryIsInTheDataDirectory()
    {
        QCOMPARE(OfflineSettings::defaultDirectory(QStringLiteral("/home/u/.local/share/araeplay")), QStringLiteral("/home/u/.local/share/araeplay/offline"));
        const OfflineSettings settings;
        QCOMPARE(settings.effectiveDirectory(QStringLiteral("/data")), QStringLiteral("/data/offline"));
        QVERIFY(!settings.storageChosen);
    }

    void aChosenDirectoryIsUsedAsItIs()
    {
        OfflineSettings settings;
        settings.storageDirectory = QStringLiteral("/mnt/music/offline");
        QCOMPARE(settings.effectiveDirectory(QStringLiteral("/data")), QStringLiteral("/mnt/music/offline"));
    }

    void aDirectoryIsCleaned()
    {
        QCOMPARE(OfflineSettings::cleanDirectory(QStringLiteral("/a/b/")), QStringLiteral("/a/b"));
        QCOMPARE(OfflineSettings::cleanDirectory(QStringLiteral("/a/./b/../c")), QStringLiteral("/a/c"));
        QCOMPARE(OfflineSettings::cleanDirectory(QStringLiteral("  /a  ")), QStringLiteral("/a"));
        QVERIFY(OfflineSettings::cleanDirectory(QString()).isEmpty());
        QVERIFY(OfflineSettings::cleanDirectory(QStringLiteral("relative/path")).isEmpty());
        QVERIFY(OfflineSettings::cleanDirectory(QStringLiteral("   ")).isEmpty());
    }

    void storedValuesThatAreNotValidGiveTheDefaults()
    {
        const OfflineSettings bad = OfflineSettings::fromStored(QStringLiteral("relative"), QStringLiteral("nonsense"), true);
        QVERIFY(bad.storageDirectory.isEmpty());
        QVERIFY(bad.quality.isOriginal());
        QVERIFY(bad.storageChosen);

        const OfflineSettings good = OfflineSettings::fromStored(QStringLiteral("/x/y/"), QStringLiteral("opus@96"), false);
        QCOMPARE(good.storageDirectory, QStringLiteral("/x/y"));
        QCOMPARE(good.quality.key(), QStringLiteral("opus@96"));
        QVERIFY(!good.storageChosen);
    }
};

QTEST_GUILESS_MAIN(TestOfflineSettings)
#include "tst_offlinesettings.moc"
