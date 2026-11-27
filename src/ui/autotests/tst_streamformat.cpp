// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_streamformat.cpp to the Rust object StreamFormat (crate flutterplay_desktop, module stream_format).
// The cases and their names are the same. The methods are instance methods of the Rust object here.
#include "flutterplay_desktop/src/stream_format.cxxqt.h"

#include "ui/shim/recordsdata.h"
#include "ui/shim/streaminfo.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTest>

using namespace Flutterplay;

class TestStreamFormatRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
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
        Rust::StreamFormat format;
        QCOMPARE(format.bitRate(kbps), text);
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
        Rust::StreamFormat format;
        QCOMPARE(format.channels(count), text);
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
        Rust::StreamFormat format;
        QCOMPARE(format.sampleRate(hertz), text);
    }

    void codecNames()
    {
        Rust::StreamFormat format;
        QCOMPARE(format.codec(QStringLiteral("opus")), QStringLiteral("Opus"));
        QCOMPARE(format.codec(QStringLiteral("mp3")), QStringLiteral("MP3"));
        QCOMPARE(format.codec(QStringLiteral("pcm_s16le")), QStringLiteral("PCM"));
        QCOMPARE(format.codec(QStringLiteral("wavpack")), QStringLiteral("WAVPACK"));
        QCOMPARE(format.codec(QString()), QString());
    }

    void sourceShowsOnlyWhatTheServerGave()
    {
        Rust::StreamFormat format;
        Song song;
        QCOMPARE(format.source(song), QString());
        song.suffix = QStringLiteral("flac");
        QCOMPARE(format.source(song), QStringLiteral("FLAC"));
        song.bitRate = 900;
        QCOMPARE(format.source(song), QStringLiteral("FLAC 900 kbps"));
        song.suffix.clear();
        QCOMPARE(format.source(song), QStringLiteral("900 kbps"));
    }

    void playingShowsOnlyKnownValues()
    {
        Rust::StreamFormat format;
        StreamInfo info;
        QCOMPARE(format.playing(info), QString());
        info.codec = QStringLiteral("opus");
        info.sampleRate = 48000;
        info.channels = 2;
        QCOMPARE(format.playing(info), QStringLiteral("Opus, 48 kHz, stereo"));
        info.bitRate = 128'400;
        QCOMPARE(format.playing(info), QStringLiteral("Opus 128 kbps, 48 kHz, stereo"));
        info.codec.clear();
        info.channels = 0;
        QCOMPARE(format.playing(info), QStringLiteral("128 kbps, 48 kHz"));
    }

    /// The Rust object has the contract of the C++ class (the file of the type). The registration is in qmltypes.h and tst_qmlcontract.
    void theContractOfStreamFormatStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/StreamFormat.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "StreamFormat.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::StreamFormat::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestStreamFormatRs)
#include "tst_streamformat.moc"
