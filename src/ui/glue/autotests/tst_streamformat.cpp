// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/streamformat.h"

#include <KLocalizedString>

#include <QTest>

using namespace Araeplay;

class TestStreamFormat : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void bitRate_data()
    {
        QTest::addColumn<int>("kbps");
        QTest::addColumn<QString>("text");
        QTest::newRow("unknown") << 0 << QString();
        QTest::newRow("negative") << -5 << QString();
        QTest::newRow("small") << 64 << QStringLiteral("64 kbps");
        QTest::newRow("lossless") << 1411 << QStringLiteral("1411 kbps");
    }
    void bitRate()
    {
        QFETCH(int, kbps);
        QFETCH(QString, text);
        QCOMPARE(StreamFormat::bitRate(kbps), text);
    }

    void channels_data()
    {
        QTest::addColumn<int>("count");
        QTest::addColumn<QString>("text");
        QTest::newRow("unknown") << 0 << QString();
        QTest::newRow("mono") << 1 << QStringLiteral("mono");
        QTest::newRow("stereo") << 2 << QStringLiteral("stereo");
        QTest::newRow("surround") << 6 << QStringLiteral("6 channels");
    }
    void channels()
    {
        QFETCH(int, count);
        QFETCH(QString, text);
        QCOMPARE(StreamFormat::channels(count), text);
    }

    void sampleRate_data()
    {
        QTest::addColumn<int>("hertz");
        QTest::addColumn<QString>("text");
        QTest::newRow("unknown") << 0 << QString();
        QTest::newRow("cd") << 44100 << QStringLiteral("44.1 kHz");
        QTest::newRow("opus") << 48000 << QStringLiteral("48 kHz");
        QTest::newRow("telephone") << 8000 << QStringLiteral("8 kHz");
        QTest::newRow("high") << 96000 << QStringLiteral("96 kHz");
        QTest::newRow("odd") << 22050 << QStringLiteral("22.1 kHz");
    }
    void sampleRate()
    {
        QFETCH(int, hertz);
        QFETCH(QString, text);
        QCOMPARE(StreamFormat::sampleRate(hertz), text);
    }

    void codecNames()
    {
        QCOMPARE(StreamFormat::codec(QStringLiteral("opus")), QStringLiteral("Opus"));
        QCOMPARE(StreamFormat::codec(QStringLiteral("mp3")), QStringLiteral("MP3"));
        QCOMPARE(StreamFormat::codec(QStringLiteral("pcm_s16le")), QStringLiteral("PCM"));
        QCOMPARE(StreamFormat::codec(QStringLiteral("wavpack")), QStringLiteral("WAVPACK"));
        QCOMPARE(StreamFormat::codec(QString()), QString());
    }

    void sourceShowsOnlyWhatTheServerGave()
    {
        Song song;
        QCOMPARE(StreamFormat::source(song), QString());
        song.suffix = QStringLiteral("flac");
        QCOMPARE(StreamFormat::source(song), QStringLiteral("FLAC"));
        song.bitRate = 900;
        QCOMPARE(StreamFormat::source(song), QStringLiteral("FLAC 900 kbps"));
        song.suffix.clear();
        QCOMPARE(StreamFormat::source(song), QStringLiteral("900 kbps"));
    }

    void playingShowsOnlyKnownValues()
    {
        StreamInfo info;
        QCOMPARE(StreamFormat::playing(info), QString());
        info.codec = QStringLiteral("opus");
        info.sampleRate = 48000;
        info.channels = 2;
        QCOMPARE(StreamFormat::playing(info), QStringLiteral("Opus, 48 kHz, stereo"));
        info.bitRate = 128'400;
        QCOMPARE(StreamFormat::playing(info), QStringLiteral("Opus 128 kbps, 48 kHz, stereo"));
        info.codec.clear();
        info.channels = 0;
        QCOMPARE(StreamFormat::playing(info), QStringLiteral("128 kbps, 48 kHz"));
    }
};

QTEST_GUILESS_MAIN(TestStreamFormat)
#include "tst_streamformat.moc"
