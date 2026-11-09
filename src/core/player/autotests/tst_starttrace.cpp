// SPDX-License-Identifier: GPL-3.0-or-later
// The trace of the start of a song: the lines for a start with the fake server, and no line when the category is off.
#include "core/api/subsonicauth.h"
#include "core/api/subsonicclient.h"
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "testing/fakenavidrome.h"

#include <QFile>
#include <QLoggingCategory>
#include <QNetworkAccessManager>
#include <QDir>
#include <QFileInfo>
#include <QTemporaryDir>
#include <QTest>

#include <algorithm>
#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
QStringList g_traceLines;

void collectTrace(QtMsgType, const QMessageLogContext &context, const QString &message)
{
    if (context.category && QByteArray(context.category) == "araeplay.start") {
        g_traceLines.append(message);
    }
}

/// The names of the steps in the order of the lines.
QStringList stepNames()
{
    QStringList names;
    for (const QString &line : std::as_const(g_traceLines)) {
        names.append(line.section(QLatin1Char(' '), 0, 0));
    }
    return names;
}
} // namespace

class TestStartTrace : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15000;

    QNetworkAccessManager m_manager;
    HttpTransport m_transport{&m_manager};
    QByteArray m_wav;
    QtMessageHandler m_previousHandler = nullptr;

    /// Play two songs of the fake server from the first one, and wait until the audio of the first song runs.
    /// With "localFile" the first song plays from this file.
    void playTwoSongs(const QString &localFile = QString())
    {
        FakeNavidrome server(1, 1, 2);
        server.streamData = m_wav;
        QVERIFY(server.start());
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);

        MpvPlayer player;
        PlayQueueModel queue;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(player.initialize(options));
        PlaybackController controller(&player, &queue);
        controller.setStreamUrlProvider([&client](const Song &song) {
            return client.streamUrl(song.id).toString(QUrl::FullyEncoded);
        });
        controller.setStreamTraceProvider([](const Song &) {
            return QStringLiteral("stream=direct max-kbps=0");
        });
        if (!localFile.isEmpty()) {
            controller.setLocalFileProvider([&localFile](const Song &song) {
                return song.id == QLatin1String("s0-0-0") ? localFile : QString();
            });
        }
        QList<Song> songs;
        for (const QString &id : {QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}) {
            Song song;
            song.id = id;
            songs.append(song);
        }

        controller.playSongs(songs, 0);
        QTRY_COMPARE_WITH_TIMEOUT(player.state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controller.positionMs() > 300, waitMs);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString path = dir.filePath(QStringLiteral("click.wav"));
        QVERIFY(writeClickTrack(path, 5));
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_wav = file.readAll();
        m_previousHandler = qInstallMessageHandler(collectTrace);
    }

    void cleanupTestCase()
    {
        qInstallMessageHandler(m_previousHandler);
    }

    void init()
    {
        g_traceLines.clear();
    }

    void cleanup()
    {
        QLoggingCategory::setFilterRules(QStringLiteral("araeplay.start.debug=false"));
    }

    void linesOfAStartComeInTheOrderOfTheSteps()
    {
        QLoggingCategory::setFilterRules(QStringLiteral("araeplay.start.debug=true"));
        playTwoSongs();

        const QStringList names = stepNames();
        const QStringList expected{
            QStringLiteral("request"),
            QStringLiteral("current-song-changed"),
            QStringLiteral("loadfile"),
            QStringLiteral("queue-changed"),
            QStringLiteral("mpv-start-file"),
            QStringLiteral("mpv-file-loaded"),
            QStringLiteral("first-audio"),
        };
        QList<qsizetype> positions;
        for (const QString &name : expected) {
            QCOMPARE(names.count(name), 1);
            positions.append(names.indexOf(name));
        }
        QVERIFY2(std::is_sorted(positions.begin(), positions.end()), qPrintable(g_traceLines.join(QLatin1Char('\n'))));
        QVERIFY(names.contains(QStringLiteral("event-loop-gap")));

        // Each line has the time and the id of the song. The trace holds no address and no login data.
        for (const QString &line : std::as_const(g_traceLines)) {
            QVERIFY2(line.contains(QStringLiteral(" t=")), qPrintable(line));
            QVERIFY2(line.contains(QStringLiteral("song=s0-0-0")), qPrintable(line));
            QVERIFY2(!line.contains(QStringLiteral("http")) && !line.contains(QStringLiteral("127.0.0.1")), qPrintable(line));
        }
        QVERIFY(g_traceLines.at(0).contains(QStringLiteral("reason=click")));
        QVERIFY(g_traceLines.at(names.indexOf(QStringLiteral("loadfile"))).contains(QStringLiteral("stream=direct max-kbps=0")));
    }

    void aSongFromAFileHasTheStreamKindCachedAndNoPath()
    {
        QLoggingCategory::setFilterRules(QStringLiteral("araeplay.start.debug=true"));
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString path = dir.filePath(QStringLiteral("a folder ä/click.wav"));
        QVERIFY(QDir().mkpath(QFileInfo(path).absolutePath()));
        QVERIFY(writeClickTrack(path, 5));
        playTwoSongs(path);

        const QStringList names = stepNames();
        QVERIFY(names.contains(QStringLiteral("loadfile")));
        const QString line = g_traceLines.at(names.indexOf(QStringLiteral("loadfile")));
        QVERIFY2(line.contains(QStringLiteral("stream=cached")), qPrintable(line));
        for (const QString &traceLine : std::as_const(g_traceLines)) {
            QVERIFY2(!traceLine.contains(dir.path()), qPrintable(traceLine));
        }
    }

    void nothingIsLoggedWhenTheCategoryIsOff()
    {
        QLoggingCategory::setFilterRules(QStringLiteral("araeplay.start.debug=false"));
        playTwoSongs();
        QVERIFY2(g_traceLines.isEmpty(), qPrintable(g_traceLines.join(QLatin1Char('\n'))));
    }
};

QTEST_GUILESS_MAIN(TestStartTrace)
#include "tst_starttrace.moc"
