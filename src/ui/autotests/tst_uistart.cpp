// SPDX-License-Identifier: GPL-3.0-or-later
// The start of an album and the change of a song: the time from the request to the first audio, and the stalls of the event loop.
// The test prints a timeline. Set these variables to change the load:
//   FLUTTERPLAY_BENCH_SONGS      the number of songs in the album (20 by default)
//   FLUTTERPLAY_BENCH_LATENCY_MS the delay of each answer of the fake server (0 by default)
//   FLUTTERPLAY_BENCH_PANEL      0 hides the queue in the side panel (1 by default)
//   FLUTTERPLAY_BENCH_PROFILE    the file for the samples of the stack of the start of an album (see stacksampler.h)
//   FLUTTERPLAY_BENCH_REPEAT     the number of extra starts of an album after the measure, for a sampling profiler (0 by default)
#include "stacksampler.h"
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QElapsedTimer>
#include <QIcon>
#include <QQuickStyle>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>

#include <clocale>

using namespace Flutterplay;
using Testing::invoke;
using Testing::prop;
using Testing::setProp;

namespace
{
constexpr int kTickMs = 10;

/// Records when things happen after a start, and the longest time in which the event loop did not run.
class Timeline : public QObject
{
    Q_OBJECT

public:
    explicit Timeline(QObject *parent = nullptr)
        : QObject(parent)
    {
        m_tick.setInterval(kTickMs);
        connect(&m_tick, &QTimer::timeout, this, [this]() {
            const qint64 now = m_clock.nsecsElapsed();
            const qint64 gap = now - m_lastTick;
            m_lastTick = now;
            if (gap > m_longestGapNs) {
                m_longestGapNs = gap;
            }
            if (gap > 30 * 1000 * 1000) {
                m_stalls.append({(now - gap) / 1000000, gap / 1000000});
            }
        });
    }

    void begin()
    {
        m_marks.clear();
        m_stalls.clear();
        m_longestGapNs = 0;
        m_clock.start();
        m_lastTick = 0;
        m_tick.start();
    }

    void end()
    {
        m_tick.stop();
    }

    /// Mark "name" each time "object" emits "signal" (the signal in the form of the macro SIGNAL). The object is any QObject, as QML sees it.
    void markOn(QObject *object, const char *signal, const QString &name)
    {
        const int index = object->metaObject()->indexOfSignal(QMetaObject::normalizedSignature(signal + 1).constData());
        QVERIFY(index >= 0);
        m_signalNames.insert({object, index}, name);
        QVERIFY(connect(object, signal, this, SLOT(onSignal())));
    }

    void mark(const QString &name)
    {
        for (const auto &entry : std::as_const(m_marks)) {
            if (entry.first == name) {
                return; // Only the first time counts.
            }
        }
        m_marks.append({name, m_clock.nsecsElapsed() / 1000000});
    }

    qint64 at(const QString &name) const
    {
        for (const auto &entry : m_marks) {
            if (entry.first == name) {
                return entry.second;
            }
        }
        return -1;
    }

    /// True when both events happened, and the first one came before the second one.
    bool happenedBefore(const QString &first, const QString &second) const
    {
        int firstIndex = -1;
        int secondIndex = -1;
        for (int i = 0; i < m_marks.size(); ++i) {
            if (m_marks.at(i).first == first) {
                firstIndex = i;
            } else if (m_marks.at(i).first == second) {
                secondIndex = i;
            }
        }
        return firstIndex >= 0 && secondIndex >= 0 && firstIndex < secondIndex;
    }

    qint64 longestGapMs() const
    {
        return m_longestGapNs / 1000000;
    }

    void print(const QString &title) const
    {
        QStringList lines;
        lines << QStringLiteral("--- %1").arg(title);
        for (const auto &entry : m_marks) {
            lines << QStringLiteral("  %1 ms  %2").arg(entry.second, 6).arg(entry.first);
        }
        for (const auto &stall : m_stalls) {
            lines << QStringLiteral("  stall of %1 ms at %2 ms").arg(stall.second).arg(stall.first);
        }
        lines << QStringLiteral("  longest gap of the event loop: %1 ms").arg(longestGapMs());
        qInfo().noquote() << lines.join(QLatin1Char('\n'));
    }

private Q_SLOTS:
    void onSignal()
    {
        mark(m_signalNames.value({sender(), senderSignalIndex()}));
    }

private:
    QHash<QPair<const QObject *, int>, QString> m_signalNames;
    QElapsedTimer m_clock;
    QTimer m_tick;
    qint64 m_lastTick = 0;
    qint64 m_longestGapNs = 0;
    QList<QPair<QString, qint64>> m_marks;
    QList<QPair<qint64, qint64>> m_stalls;
};

int environmentInt(const char *name, int fallback)
{
    bool ok = false;
    const int value = qEnvironmentVariableIntValue(name, &ok);
    return ok ? value : fallback;
}
} // namespace

class TestUiStart : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    /// Connect the timeline to the signals of the playback, from the queue to the first audio.
    void watch(UiFixture &fixture, Timeline &timeline)
    {
        QObject *controller = fixture.controllerObject();
        QObject *queue = fixture.queueObject();
        timeline.markOn(queue, SIGNAL(modelReset()), QStringLiteral("queue reset"));
        timeline.markOn(queue, SIGNAL(rowsInserted(QModelIndex, int, int)), QStringLiteral("queue rows inserted"));
        timeline.markOn(queue, SIGNAL(currentSongChanged()), QStringLiteral("current song changed"));
        // The Rust view has no player signals (PlaybackController.rust-omit.json). The first position change after a request marks the first audio.
        timeline.markOn(controller, SIGNAL(positionChanged()), QStringLiteral("first audio"));
        connect(fixture.window, &QQuickWindow::frameSwapped, &timeline, [&timeline]() { timeline.mark(QStringLiteral("first frame")); });
    }

    /// Prepare a window with an album of the size in the environment, and the queue panel.
    bool prepare(UiFixture &fixture)
    {
        if (!fixture.load()) {
            return false;
        }
        fixture.server.latencyMs = 0; // The sign-in is not part of the measure.
        if (!fixture.connectToServer()) {
            return false;
        }
        fixture.window->resize(1100, 700);
        QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage")));
        if (environmentInt("FLUTTERPLAY_BENCH_PANEL", 1) != 0) {
            setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("queue"));
            setProp(fixture.settingsObject(), "sidePanelVisible", true);
        }
        QTest::qWait(800);
        fixture.server.latencyMs = environmentInt("FLUTTERPLAY_BENCH_LATENCY_MS", 0);
        return true;
    }

    static bool audioRuns(UiFixture &fixture)
    {
        return prop<bool>(fixture.controllerObject(), "playing") && !prop<bool>(fixture.controllerObject(), "loading");
    }

    void startAlbum(UiFixture &fixture, const QString &albumId, Timeline &timeline)
    {
        // The call is the one that the QML action "PlayAction" makes.
        timeline.begin();
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), albumId}});
        timeline.mark(QStringLiteral("play() returned"));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void startOfAnAlbum()
    {
        const int songs = environmentInt("FLUTTERPLAY_BENCH_SONGS", 20);
        UiFixture fixture(m_config.filePath(QStringLiteral("album")), 2, 2, songs);
        QVERIFY(prepare(fixture));
        Timeline timeline;
        watch(fixture, timeline);

        StackSampler sampler(qgetenv("FLUTTERPLAY_BENCH_PROFILE"));
        sampler.start(1000);
        QSignalSpy resets(fixture.queueObject(), SIGNAL(modelReset()));
        QSignalSpy inserts(fixture.queueObject(), SIGNAL(rowsInserted(QModelIndex, int, int)));
        sampler.setEnabled(true);
        startAlbum(fixture, QStringLiteral("al0-0"), timeline);
        QVERIFY(QTest::qWaitFor([&]() { return timeline.at(QStringLiteral("first audio")) >= 0; }, 20'000));
        QTest::qWait(1500); // The work after the first audio counts too.
        timeline.end();
        timeline.print(QStringLiteral("start of an album with %1 songs").arg(songs));

        QCOMPARE(prop<int>(fixture.queueObject(), "count"), songs);
        // One change of the model brings the whole album into the queue.
        QCOMPARE(resets.size() + inserts.size(), 1);
        QVERIFY(audioRuns(fixture));
        // A generous limit. A block of the event loop for seconds is a defect on any machine.
        QVERIFY2(timeline.longestGapMs() < 3000, qPrintable(QStringLiteral("The event loop stood still for %1 ms.").arg(timeline.longestGapMs())));

        for (int turn = 0; turn < environmentInt("FLUTTERPLAY_BENCH_REPEAT", 0); ++turn) {
            invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), turn % 2 == 0 ? QStringLiteral("al0-1") : QStringLiteral("al0-0")}});
            QTest::qWait(400);
        }
        sampler.setEnabled(false);
        sampler.stop();
    }

    void loadPopulatesInitialStateBeforeConnect()
    {
        const QString configPath = m_config.filePath(QStringLiteral("initial-state"));
        QTemporaryDir offlineRoot;
        QVERIFY(offlineRoot.isValid());
        {
            Rust::AppSettings saved;
            saved.setConfigPath(configPath);
            saved.setOfflineSettings(offlineRoot.path(), QStringLiteral("mp3@192"), true);
            saved.shutdown();
        }
        UiFixture fixture(configPath, 1, 1, 2);
        QVERIFY(fixture.load());
        // Immediately after load() returns (before connectToServer()), initial state is populated on the QObjects.
        QCOMPARE(prop<bool>(fixture.offlineControllerObject(), "storageChosen"), true);
        QCOMPARE(prop<QString>(fixture.offlineControllerObject(), "storageDirectory"), offlineRoot.path());
        QCOMPARE(prop<QString>(fixture.offlineControllerObject(), "format"), QStringLiteral("mp3"));
        QCOMPARE(prop<int>(fixture.offlineControllerObject(), "bitRate"), 192);
        QCOMPARE(fixture.session.getState(), Backend::BackendState::NoServer);
        QCOMPARE(fixture.session.offlineModeOf()->getState(), Rust::OfflineMode::OfflineModeState::Online);
        QVERIFY(fixture.session.offlineModeOf()->getGroupAvailable());
    }

    void startOfAnAlbumDuringALibrarySync()
    {
        // A big library: the sync parses the answers and writes the songs while the user starts an album.
        // The fake server runs in this process, on this thread. The stalls of the loop hold the work of the server too.
        UiFixture fixture(m_config.filePath(QStringLiteral("sync")), 20, 10, 50);
        QVERIFY(prepare(fixture));
        Timeline timeline;
        watch(fixture, timeline);
        StackSampler sampler(qgetenv("FLUTTERPLAY_BENCH_PROFILE"));
        sampler.start(1000);
        sampler.setEnabled(true);
        timeline.begin();
        invoke(fixture.sessionObject(), "refresh", true);
        QVERIFY(QTest::qWaitFor([&]() { return prop<bool>(fixture.sessionObject(), "syncing"); }, 5'000));
        timeline.mark(QStringLiteral("sync running"));
        QTest::qWait(300);
        const qint64 playAt = timeline.at(QStringLiteral("sync running")) + 300;
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        timeline.mark(QStringLiteral("play() returned"));
        QVERIFY(QTest::qWaitFor([&]() { return timeline.at(QStringLiteral("first audio")) >= 0; }, 60'000));
        const qint64 audioAt = timeline.at(QStringLiteral("first audio"));
        QVERIFY(QTest::qWaitFor([&]() { return !prop<bool>(fixture.sessionObject(), "syncing"); }, 120'000));
        timeline.mark(QStringLiteral("sync done"));
        timeline.end();
        sampler.setEnabled(false);
        sampler.stop();
        timeline.print(QStringLiteral("album start during a sync of 10000 songs (click at about %1 ms, audio %2 ms after it)").arg(playAt).arg(audioAt - playAt));
    }

    void nextSongInAnAlbum()
    {
        const int songs = environmentInt("FLUTTERPLAY_BENCH_SONGS", 20);
        UiFixture fixture(m_config.filePath(QStringLiteral("next")), 2, 2, songs);
        QVERIFY(prepare(fixture));
        Timeline warmup;
        startAlbum(fixture, QStringLiteral("al0-0"), warmup);
        QVERIFY(QTest::qWaitFor([&]() { return audioRuns(fixture); }, 20'000));
        QTest::qWait(1000);
        warmup.end();

        Timeline timeline;
        watch(fixture, timeline);
        timeline.begin();
        invoke(fixture.controllerObject(), "next");
        timeline.mark(QStringLiteral("next() returned"));
        QVERIFY(QTest::qWaitFor([&]() { return timeline.at(QStringLiteral("first audio")) >= 0; }, 20'000));
        QTest::qWait(1000);
        timeline.end();
        timeline.print(QStringLiteral("next song in an album with %1 songs").arg(songs));
        QCOMPARE(prop<int>(fixture.queueObject(), "currentIndex"), 1);
    }

    void skipToAFarSong()
    {
        const int songs = environmentInt("FLUTTERPLAY_BENCH_SONGS", 20);
        UiFixture fixture(m_config.filePath(QStringLiteral("skip")), 2, 2, songs);
        QVERIFY(prepare(fixture));
        Timeline warmup;
        startAlbum(fixture, QStringLiteral("al0-0"), warmup);
        QVERIFY(QTest::qWaitFor([&]() { return audioRuns(fixture); }, 20'000));
        QTest::qWait(1000);
        warmup.end();

        Timeline timeline;
        watch(fixture, timeline);
        timeline.begin();
        invoke(fixture.controllerObject(), "playIndex", songs - 1);
        timeline.mark(QStringLiteral("playIndex() returned"));
        QVERIFY(QTest::qWaitFor([&]() { return timeline.at(QStringLiteral("first audio")) >= 0; }, 20'000));
        QTest::qWait(1000);
        timeline.end();
        timeline.print(QStringLiteral("jump to the last song of %1").arg(songs));
        QCOMPARE(prop<int>(fixture.queueObject(), "currentIndex"), songs - 1);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiStart test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uistart.moc"
