// SPDX-License-Identifier: GPL-3.0-or-later
// The queue in the side panel: the length of each song, the time that is left, the clock times, the covers, and the layout while a song plays.
#include "uifixture.h"

#include "group/groupplayback.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QIcon>
#include <QLocale>
#include <QMutex>
#include <QMutexLocker>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTest>

#include <clocale>

using namespace Araeplay;

namespace
{
/// Counts the requests for images and gives them to the real provider.
class CountingProvider : public CoverArtImageProvider
{
public:
    using CoverArtImageProvider::CoverArtImageProvider;

    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override
    {
        {
            const QMutexLocker locker(&m_mutex);
            m_ids.append(id);
        }
        return CoverArtImageProvider::requestImageResponse(id, requestedSize);
    }

    QStringList ids() const
    {
        const QMutexLocker locker(&m_mutex);
        return m_ids;
    }

private:
    mutable QMutex m_mutex;
    QStringList m_ids;
};

/// The second device of a test.
struct Peer {
    Peer(const QTemporaryDir &directory, Testing::FakeNavidrome &server)
        : session(directory.filePath(QStringLiteral("data")), directory.filePath(QStringLiteral("cache")), &credentials)
        , playback(&session)
        , fakeServer(server)
    {
        playback.setGroupDiscovery(&publisher, &browserBackend);
    }

    bool start()
    {
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        if (!playback.initialize(options)) {
            return false;
        }
        session.start();
        session.connectToServer(QStringLiteral("Peer"), fakeServer.url().toString(), fakeServer.user, fakeServer.password);
        session.confirmPlainHttp();
        return QTest::qWaitFor([this]() { return session.state() == Session::Ready; }, 15'000)
            && QTest::qWaitFor([this]() { return !session.isSyncing(); }, 30'000);
    }

    Testing::MemoryCredentialStore credentials;
    Testing::FakePublisher publisher;
    Testing::FakeBrowserBackend browserBackend;
    Session session;
    Playback playback;
    Testing::FakeNavidrome &fakeServer;
};

Song makeSong(int number, qint64 durationMs, const QString &coverPrefix = QStringLiteral("mf-cover-"))
{
    Song song;
    song.id = QStringLiteral("s0-0-%1").arg(number % 3);
    song.title = QStringLiteral("Song %1").arg(number);
    song.artistName = QStringLiteral("Artist %1").arg(number);
    song.albumName = QStringLiteral("Album");
    song.albumId = QStringLiteral("al0-0");
    song.coverArtId = coverPrefix + QString::number(number);
    song.durationMs = durationMs;
    return song;
}

QList<Song> makeSongs(int count, qint64 durationMs, const QString &coverPrefix = QStringLiteral("mf-cover-"))
{
    QList<Song> songs;
    for (int i = 0; i < count; ++i) {
        songs.append(makeSong(i, durationMs, coverPrefix));
    }
    return songs;
}

QList<QQuickItem *> itemsBelow(QQuickItem *root)
{
    QList<QQuickItem *> items;
    for (QQuickItem *child : root->childItems()) {
        items.append(child);
        items.append(itemsBelow(child));
    }
    return items;
}

QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
{
    const auto items = itemsBelow(window->contentItem());
    for (QQuickItem *item : items) {
        if (item->objectName() == name) {
            return item;
        }
    }
    return nullptr;
}

QList<QQuickItem *> itemsNamed(QQuickWindow *window, const QString &name)
{
    QList<QQuickItem *> result;
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->objectName() == name && item->isVisible()) {
            result.append(item);
        }
    }
    return result;
}

void showQueue(UiFixture &fixture)
{
    fixture.settings.setSidePanelModule(QStringLiteral("queue"));
    fixture.settings.setSidePanelVisible(true);
    QTest::qWait(500);
}

void save(QQuickWindow *window, const QString &name)
{
    const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
    if (!directory.isEmpty()) {
        QDir().mkpath(directory);
        QTest::qWait(500);
        QVERIFY(window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png"))));
    }
}

QString clockText(const QDateTime &start, qint64 offsetMs)
{
    return QLocale().toString(start.addMSecs(offsetMs).time(), QLocale::ShortFormat);
}
} // namespace

class TestUiQueue : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;
    QTemporaryDir m_peerDirectory;

    QString configFile(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void theScheduleCountsTheRestFromThePosition()
    {
        UiFixture fixture(configFile("schedule"));
        QVERIFY(fixture.load());
        QueueSchedule *schedule = fixture.playback.schedule();
        const QDateTime start(QDate(2026, 11, 7), QTime(21, 0, 0));
        schedule->setClock([start]() { return start; });
        PlayQueueModel *queue = fixture.playback.queue();
        queue->replace({makeSong(0, 200'000), makeSong(1, 180'000), makeSong(2, 60'000)}, 0);

        QCOMPARE(schedule->totalMs(), 440'000);
        QCOMPARE(schedule->remainingMs(), 440'000);
        QVERIFY(schedule->lengthsComplete());
        QCOMPARE(schedule->totalText(), QStringLiteral("0:07:20"));
        QCOMPARE(schedule->startText(0), i18nc("@info the song plays now", "now"));
        QCOMPARE(schedule->startText(1), clockText(start, 200'000));
        QCOMPARE(schedule->startText(2), clockText(start, 380'000));
        QCOMPARE(schedule->lengthText(1), QStringLiteral("3:00"));

        // The songs before the current song do not play again.
        queue->setCurrentIndex(1);
        QCOMPARE(schedule->remainingMs(), 240'000);
        QCOMPARE(schedule->totalMs(), 440'000);
        QVERIFY(schedule->startText(0).isEmpty());
        QCOMPARE(schedule->startText(2), clockText(start, 180'000));
        QCOMPARE(schedule->startText(7), QString());
    }

    void theScheduleFollowsThePlayOrderOfTheShuffle()
    {
        UiFixture fixture(configFile("shuffle"));
        QVERIFY(fixture.load());
        QueueSchedule *schedule = fixture.playback.schedule();
        PlayQueueModel *queue = fixture.playback.queue();
        queue->replace({makeSong(0, 10'000), makeSong(1, 20'000), makeSong(2, 40'000), makeSong(3, 80'000)}, 0);
        queue->setShuffle(true);
        const QList<int> order = queue->upcomingRows();
        QCOMPARE(order.size(), 3);
        qint64 offset = 10'000;
        for (const int row : order) {
            QCOMPARE(schedule->startOffsetMs(row), offset);
            offset += queue->songAt(row).durationMs;
        }
        QCOMPARE(schedule->remainingMs(), 150'000);
    }

    void aSongWithoutLengthMakesTheSumsLowerLimits()
    {
        UiFixture fixture(configFile("unknown"));
        QVERIFY(fixture.load());
        QueueSchedule *schedule = fixture.playback.schedule();
        fixture.playback.queue()->replace({makeSong(0, 60'000), makeSong(1, 0)}, 0);
        QVERIFY(!schedule->lengthsComplete());
        QCOMPARE(schedule->totalText(), QStringLiteral("0:01:00+"));
        QCOMPARE(schedule->remainingText(), QStringLiteral("0:01:00+"));
        QVERIFY(schedule->lengthText(1).isEmpty());
    }

    void theFooterShowsTheCountAndTheTimeThatIsLeft()
    {
        UiFixture fixture(configFile("footer"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        showQueue(fixture);
        QVERIFY(!itemNamed(fixture.window, QStringLiteral("queueFooter"))->isVisible());

        fixture.playback.queue()->replace({makeSong(0, 200'000)}, 0);
        QTRY_VERIFY(itemNamed(fixture.window, QStringLiteral("queueFooter"))->isVisible());
        QQuickItem *summary = itemNamed(fixture.window, QStringLiteral("queueSummary"));
        QVERIFY(summary);
        QCOMPARE(summary->property("text").toString(), i18np("%1 song · %2 left", "%1 songs · %2 left", 1, QStringLiteral("0:03:20")));
        fixture.playback.queue()->replace(makeSongs(3, 200'000), 0);
        QTRY_COMPARE(summary->property("text").toString(), i18np("%1 song · %2 left", "%1 songs · %2 left", 3, QStringLiteral("0:10:00")));
        save(fixture.window, QStringLiteral("queue-local"));
    }

    void theRowsShowTheLengthAndTheToggleShowsTheClockTimes()
    {
        const QString file = configFile("toggle");
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QVERIFY(fixture.connectToServer());
            QVERIFY(fixture.activate());
            fixture.window->resize(1000, 700);
            const QDateTime start = QDateTime::currentDateTime();
            fixture.playback.schedule()->setClock([]() { return QDateTime::currentDateTime(); });
            fixture.playback.queue()->replace({makeSong(0, 200'000), makeSong(1, 185'000), makeSong(2, 60'000)}, 0);
            showQueue(fixture);

            QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 3);
            auto times = [&fixture]() {
                QStringList texts;
                for (QQuickItem *item : itemsNamed(fixture.window, QStringLiteral("queueTime"))) {
                    texts.append(item->property("text").toString());
                }
                return texts;
            };
            QStringList expected{QStringLiteral("3:20"), QStringLiteral("3:05"), QStringLiteral("1:00")};
            auto sorted = [](QStringList list) {
                list.sort();
                return list;
            };
            QCOMPARE(sorted(times()), sorted(expected));

            QQuickItem *toggle = itemNamed(fixture.window, QStringLiteral("queueClockToggle"));
            QVERIFY(toggle);
            QVERIFY(!fixture.settings.queueClockTimes());
            const QPoint point = toggle->mapToScene(QPointF(toggle->width() / 2, toggle->height() / 2)).toPoint();
            QTest::mouseClick(fixture.window, Qt::LeftButton, Qt::NoModifier, point);
            QTRY_VERIFY(fixture.settings.queueClockTimes());
            // The first row says "now". The others show a clock time (a minute can pass between the lines of this test).
            QTRY_VERIFY(times().contains(i18nc("@info the song plays now", "now")));
            QVERIFY(!times().contains(QStringLiteral("3:05")));
            const QString second = QLocale().toString(QDateTime::currentDateTime().addMSecs(200'000).time(), QLocale::ShortFormat);
            const QString secondLater = QLocale().toString(QDateTime::currentDateTime().addMSecs(200'000 + 60'000).time(), QLocale::ShortFormat);
            QVERIFY2(times().contains(second) || times().contains(secondLater), qPrintable(times().join(QLatin1Char('|'))));
            Q_UNUSED(start);
            save(fixture.window, QStringLiteral("queue-clock-times"));
        }
        // The choice is saved.
        UiFixture again(file);
        QVERIFY(again.settings.queueClockTimes());
    }

    void theLayoutStaysStillWhileASongPlays()
    {
        UiFixture fixture(configFile("layout"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        showQueue(fixture);
        fixture.playback.controller()->playSongs(makeSongs(6, 12'000), 0);
        fixture.playback.controller()->setVolume(0);
        QTRY_VERIFY(fixture.playback.controller()->isPlaying());
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 6);

        auto snapshot = [&fixture]() {
            QList<qreal> sizes;
            sizes.append(itemNamed(fixture.window, QStringLiteral("queueList"))->width());
            sizes.append(itemNamed(fixture.window, QStringLiteral("queueSummary"))->width());
            for (QQuickItem *item : itemsNamed(fixture.window, QStringLiteral("queueTime"))) {
                sizes.append(item->width());
                sizes.append(item->x());
                sizes.append(item->parentItem()->width());
            }
            return sizes;
        };
        for (const bool clock : {false, true}) {
            fixture.settings.setQueueClockTimes(clock);
            QTest::qWait(200);
            const QList<qreal> first = snapshot();
            const qint64 startPosition = fixture.playback.controller()->positionMs();
            // About 2.5 seconds in turns of 5 ms: the digits of the time that is left change two times.
            for (int turn = 0; turn < 500; ++turn) {
                QTest::qWait(5);
                QCOMPARE(snapshot(), first);
            }
            QVERIFY(fixture.playback.controller()->positionMs() > startPosition + 1000);
        }
    }

    void onlyTheRowsInViewRequestACover()
    {
        UiFixture fixture(configFile("thumbs"));
        auto *provider = new CountingProvider(&fixture.session);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        showQueue(fixture);
        fixture.playback.queue()->replace(makeSongs(500, 180'000, QStringLiteral("thumb-")), 0);
        QTRY_VERIFY2_WITH_TIMEOUT(provider->ids().contains(QStringLiteral("thumb-0")), qPrintable(provider->ids().join(QLatin1Char(' '))), 10'000);
        QTest::qWait(1000);
        QStringList queueCovers;
        for (const QString &id : provider->ids()) {
            if (id.startsWith(QLatin1String("thumb-"))) {
                queueCovers.append(id);
            }
        }
        QVERIFY(!queueCovers.isEmpty());
        // A row is about 3 grid units high, and the window is 700 pixels high.
        QVERIFY2(queueCovers.size() < 60, qPrintable(QString::number(queueCovers.size())));
        QVERIFY2(queueCovers.contains(QStringLiteral("thumb-0")), qPrintable(queueCovers.join(QLatin1Char(' '))));
        QVERIFY(!queueCovers.contains(QStringLiteral("thumb-499")));
        save(fixture.window, QStringLiteral("queue-many-rows"));
    }

    void aSongInAGroupWithoutCoverIdShowsTheCoverOfItsSongId()
    {
        UiFixture fixture(configFile("groupcover"));
        auto *provider = new CountingProvider(&fixture.session);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        QVERIFY(peer.playback.group()->host(QStringLiteral("Sam’s group"), GroupMode::HostControl));
        Song song = makeSong(1, 123'000);
        song.coverArtId.clear(); // The group item has no cover art id.
        peer.playback.group()->add(song);
        Song other = makeSong(2, 77'000);
        other.coverArtId.clear();
        peer.playback.group()->add(other);
        fixture.playback.group()->join(QStringLiteral("127.0.0.1"), peer.playback.group()->port(), peer.playback.group()->joinKey(), QStringLiteral("Robin"));
        QVERIFY(QTest::qWaitFor([&fixture]() { return fixture.playback.group()->inGroup(); }, 10'000));
        QTRY_COMPARE(fixture.playback.queue()->count(), 2);

        // The song of the player has the length and the cover of the id of the song.
        QCOMPARE(fixture.playback.queue()->songAt(0).durationMs, 123'000);
        QCOMPARE(fixture.playback.queue()->songAt(0).coverArtKey(), QStringLiteral("s0-0-1"));

        showQueue(fixture);
        QTRY_COMPARE(itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 2);
        QStringList lengths;
        for (QQuickItem *item : itemsNamed(fixture.window, QStringLiteral("queueTime"))) {
            lengths.append(item->property("text").toString());
        }
        lengths.sort();
        QCOMPARE(lengths, (QStringList{QStringLiteral("1:17"), QStringLiteral("2:03")}));
        QQuickItem *summary = itemNamed(fixture.window, QStringLiteral("queueSummary"));
        QTRY_COMPARE(summary->property("text").toString(), i18np("%1 song · %2 left", "%1 songs · %2 left", 2, QStringLiteral("0:03:20")));

        // The server got the request with the song id, and the cover is in the cache.
        QTRY_VERIFY(provider->ids().contains(QStringLiteral("s0-0-1")));
        QTRY_VERIFY(provider->ids().contains(QStringLiteral("s0-0-2")));
        const QFileInfo cached(fixture.session.coverArtCache()->cachePath(QStringLiteral("s0-0-1"), 64));
        QTRY_VERIFY(cached.exists() || QFileInfo(fixture.session.coverArtCache()->cachePath(QStringLiteral("s0-0-1"), 128)).exists());
        save(fixture.window, QStringLiteral("queue-group"));

        // The bar shows the cover of the current song too.
        QVERIFY(peer.playback.group()->queue()->rowCount() == 2);
        fixture.settings.setQueueClockTimes(true);
        QTest::qWait(300);
        save(fixture.window, QStringLiteral("queue-group-clock"));
        fixture.settings.setSidePanelVisible(false);
        QTest::qWait(500);
        fixture.settings.setSidePanelWidth(240);
        fixture.settings.setSidePanelVisible(true);
        QTest::qWait(500);
        save(fixture.window, QStringLiteral("queue-group-narrow"));
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiQueue test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uiqueue.moc"
