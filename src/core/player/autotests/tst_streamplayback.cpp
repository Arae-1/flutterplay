// SPDX-License-Identifier: GPL-3.0-or-later
// End to end: mpv plays the stream address from SubsonicClient and reads it from the fake server.
#include "core/api/subsonicauth.h"
#include "core/api/subsonicclient.h"
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "testing/fakenavidrome.h"

#include <QFile>
#include <QNetworkAccessManager>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
QStringList g_logLines;

void collectLog(QtMsgType, const QMessageLogContext &, const QString &message)
{
    g_logLines.append(message);
}
} // namespace

class TestStreamPlayback : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15000;

    QNetworkAccessManager m_manager;
    HttpTransport m_transport{&m_manager};
    QByteArray m_wav;

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString path = dir.filePath(QStringLiteral("click.wav"));
        QVERIFY(writeClickTrack(path, 20));
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_wav = file.readAll();
    }

    void playsTheStreamOfTheServer()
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
        Song song;
        song.id = QStringLiteral("s0-0-0");
        queue.append({song});

        controller.play();
        QTRY_COMPARE_WITH_TIMEOUT(player.state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(controller.positionMs() > 500, waitMs);
        QVERIFY(controller.durationMs() > 19000);
        QVERIFY(server.hits(QStringLiteral("/rest/stream")) >= 1);
        const MockRequest request = server.http().requests().first();
        QCOMPARE(request.query.queryItemValue(QStringLiteral("id")), QStringLiteral("s0-0-0"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("format")), QStringLiteral("raw"));
    }

    void failureMessagesHoldNoLoginToken()
    {
        FakeNavidrome server(1, 1, 1);
        server.streamData = m_wav;
        QVERIFY(server.start());
        // A wrong password makes the server answer with an error document, which mpv cannot play.
        SubsonicClient client(ServerProfile{server.url(), server.user}, QStringLiteral("wrong password"), &m_transport);

        g_logLines.clear();
        const QtMessageHandler previous = qInstallMessageHandler(collectLog);
        QStringList errors;
        {
            MpvPlayer player;
            PlayQueueModel queue;
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QVERIFY(player.initialize(options));
            PlaybackController controller(&player, &queue);
            QUrl lastUrl;
            controller.setStreamUrlProvider([&client, &lastUrl](const Song &song) {
                lastUrl = client.streamUrl(song.id);
                return lastUrl.toString(QUrl::FullyEncoded);
            });
            connect(&controller, &PlaybackController::errorOccurred, this, [&errors](const QString &message) {
                errors.append(message);
            });
            Song song;
            song.id = QStringLiteral("s0-0-0");
            queue.append({song});
            controller.play();
            QTRY_VERIFY_WITH_TIMEOUT(!controller.isPlaying(), waitMs);
            QVERIFY(!errors.isEmpty());
            const QString token = QUrlQuery(lastUrl).queryItemValue(QStringLiteral("t"));
            QVERIFY(!token.isEmpty());
            const QStringList everything = g_logLines + errors;
            for (const QString &line : everything) {
                QVERIFY2(!line.contains(token), qPrintable(line));
                QVERIFY2(!line.contains(QStringLiteral("wrong password")), qPrintable(line));
            }
        }
        qInstallMessageHandler(previous);
    }
};

QTEST_GUILESS_MAIN(TestStreamPlayback)
#include "tst_streamplayback.moc"
