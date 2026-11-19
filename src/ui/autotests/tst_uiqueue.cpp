// SPDX-License-Identifier: GPL-3.0-or-later
// The queue in the side panel: the length of each song, the time that is left, the clock times, the covers, and the layout while a song plays.
#include "uifixture.h"

#include "core/library/libraryservice.h"
#include "core/library/librarystore.h"
#include "core/queue/queuecode.h"
#include "group/groupplayback.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QClipboard>
#include <QJSValue>
#include <QDir>
#include <QFile>
#include <QIcon>
#include <QLocale>
#include <QMutex>
#include <QMutexLocker>
#include <QQmlApplicationEngine>
#include <QQuickItem>
#include <QQuickStyle>
#include <QSignalSpy>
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

/// The item of a menu with an object name. The items of a menu are not children of the menu in the tree of objects.
QObject *menuItemNamed(QQmlApplicationEngine &engine, QObject *menu, const QString &name)
{
    const QJSValue find = engine.evaluate(QStringLiteral(
        "(function(menu, name) {"
        "  for (var i = 0; i < menu.count; ++i) {"
        "    if (menu.itemAt(i).objectName === name) { return menu.itemAt(i); }"
        "  }"
        "  return null;"
        "})"));
    return find.call({engine.newQObject(menu), name}).toQObject();
}

bool hasText(QQuickWindow *window, const QString &text)
{
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->isVisible() && item->property("text").toString() == text) {
            return true;
        }
    }
    return false;
}

/// The visible button with a text.
QQuickItem *buttonWithText(QQuickWindow *window, const QString &text)
{
    for (QQuickItem *item : itemsBelow(window->contentItem())) {
        if (item->isVisible() && item->metaObject()->indexOfProperty("text") >= 0 && item->property("text").toString() == text
            && item->metaObject()->indexOfSignal("clicked()") >= 0) {
            return item;
        }
    }
    return nullptr;
}

void click(QQuickWindow *window, QQuickItem *item)
{
    const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
}

/// Remove the songs from the library cache of the session, so that the code import has to ask the server.
bool emptyLibraryCache(Session &session)
{
    bool done = false;
    session.library()->run<bool>(
        [](LibraryStore &store) {
            return store.prune(store.nextGeneration());
        },
        &session,
        [&done](bool) {
            done = true;
        });
    return QTest::qWaitFor([&done]() { return done; }, 5'000);
}

QString codeOf(const QStringList &ids)
{
    return QueueCode::encode(ids);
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

    void theQueueMenuHasTheShareEntriesAndTheyNeedASong()
    {
        UiFixture fixture(configFile("sharemenu"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        showQueue(fixture);
        QQuickItem *button = itemNamed(fixture.window, QStringLiteral("queueMenuButton"));
        QVERIFY(button);
        QObject *menu = button->findChild<QObject *>(QStringLiteral("queueShareMenu"));
        QVERIFY(menu);
        QObject *copy = menuItemNamed(fixture.engine, menu, QStringLiteral("queueCopyCodeItem"));
        QObject *saveItem = menuItemNamed(fixture.engine, menu, QStringLiteral("queueSaveFileItem"));
        QObject *load = menuItemNamed(fixture.engine, menu, QStringLiteral("queueLoadItem"));
        QVERIFY(copy && saveItem && load);
        QCOMPARE(copy->property("text").toString(), QStringLiteral("Copy queue code"));
        QCOMPARE(saveItem->property("text").toString(), QStringLiteral("Save queue to file…"));
        QCOMPARE(load->property("text").toString(), QStringLiteral("Load queue code or file…"));
        QVERIFY(!copy->property("enabled").toBool());
        QVERIFY(!saveItem->property("enabled").toBool());
        QVERIFY(load->property("enabled").toBool());

        fixture.playback.queue()->replace(makeSongs(3, 60'000), 0);
        QTRY_VERIFY(copy->property("enabled").toBool());
        QVERIFY(saveItem->property("enabled").toBool());

        click(fixture.window, button);
        QTRY_VERIFY(menu->property("visible").toBool());
        QTest::qWait(300);
        save(fixture.window, QStringLiteral("share-menu"));
    }

    void copyQueueCodePutsTheIdsOnTheClipboardAndShowsAMessage()
    {
        UiFixture fixture(configFile("sharecopy"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        showQueue(fixture);
        // Song 0 and song 3 have the same id: the queue holds a song twice.
        fixture.playback.queue()->replace(makeSongs(4, 60'000), 0);
        QObject *menu = itemNamed(fixture.window, QStringLiteral("queueMenuButton"))->findChild<QObject *>(QStringLiteral("queueShareMenu"));
        QObject *copy = menuItemNamed(fixture.engine, menu, QStringLiteral("queueCopyCodeItem"));
        QGuiApplication::clipboard()->clear();
        QTest::failOnWarning(QRegularExpression(QStringLiteral("is not a function")));
        QVERIFY(QMetaObject::invokeMethod(copy, "triggered"));
        QTRY_VERIFY(QGuiApplication::clipboard()->text().startsWith(QLatin1String("araeplay-queue:1:")));
        QTRY_VERIFY(hasText(fixture.window, QStringLiteral("Queue code copied")));
        const QueueCode::Decoded decoded = QueueCode::decode(QGuiApplication::clipboard()->text());
        QVERIFY(decoded.ok());
        QCOMPARE(decoded.ids, (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-0")}));
        // The code holds the ids and nothing else.
        QVERIFY(!QGuiApplication::clipboard()->text().contains(fixture.server.user));
        QVERIFY(!QGuiApplication::clipboard()->text().contains(QStringLiteral("127.0.0.1")));
    }

    void anImportFromTheCacheNeedsNoRequestAndCountsTheUnknownIds()
    {
        UiFixture fixture(configFile("importcache"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        Q_UNUSED(window);
        QueueSharing *sharing = fixture.playback.sharing();
        fixture.server.clearHits();
        QVERIFY(sharing->load(codeOf({QStringLiteral("s0-0-1"), QStringLiteral("nope"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1")})));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QCOMPARE(sharing->found(), 3);
        QCOMPARE(sharing->missing(), 1);
        QCOMPARE(sharing->total(), 3);
        QVERIFY(sharing->summaryText().startsWith(QStringLiteral("3 songs · ")));
        QCOMPARE(sharing->missingText(), QStringLiteral("1 song is not available on this server."));
        // Only the id that the cache does not hold goes to the server.
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getSong")), 1);
    }

    void anImportAsksTheServerForSongsThatTheCacheLacks()
    {
        UiFixture fixture(configFile("importserver"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(emptyLibraryCache(fixture.session));
        QueueSharing *sharing = fixture.playback.sharing();
        QStringList ids{QStringLiteral("s0-0-1"), QStringLiteral("s1-0-2")};
        for (int i = 0; i < 15; ++i) {
            ids.append(QStringLiteral("x%1").arg(i));
        }
        fixture.server.clearHits();
        QVERIFY(sharing->load(codeOf(ids)));
        QCOMPARE(sharing->state(), QueueSharing::State::Resolving);
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getSong")), 17);
        QCOMPARE(sharing->resolved(), 17);
        QCOMPARE(sharing->found(), 2);
        QCOMPARE(sharing->missing(), 15);
        // The songs keep the order of the code, and they are complete songs.
        QVERIFY(sharing->apply(QueueSharing::Mode::AddToEnd).contains(QStringLiteral("Added 2 songs.")));
        QCOMPARE(fixture.playback.queue()->songAt(0).id, QStringLiteral("s0-0-1"));
        QCOMPARE(fixture.playback.queue()->songAt(1).id, QStringLiteral("s1-0-2"));
        QVERIFY(!fixture.playback.queue()->songAt(1).title.isEmpty());
    }

    void anImportAsksTheServerForAtMostTheLimitOfIds()
    {
        UiFixture fixture(configFile("importlimit"), 10, 10, 6);
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(emptyLibraryCache(fixture.session));
        QStringList ids;
        for (int artist = 0; artist < 10; ++artist) {
            for (int album = 0; album < 10; ++album) {
                for (int song = 0; song < 6; ++song) {
                    ids.append(QStringLiteral("s%1-%2-%3").arg(artist).arg(album).arg(song));
                }
            }
        }
        QCOMPARE(ids.size(), 600);
        QVERIFY(QueueSharing::kMaxLookups < ids.size());
        fixture.server.clearHits();
        QueueSharing *sharing = fixture.playback.sharing();
        QVERIFY(sharing->load(codeOf(ids)));
        QTRY_COMPARE_WITH_TIMEOUT(sharing->state(), QueueSharing::State::Ready, 30'000);
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getSong")), QueueSharing::kMaxLookups);
        QCOMPARE(sharing->found(), QueueSharing::kMaxLookups);
        // The ids beyond the limit count as not available.
        QCOMPARE(sharing->missing(), 100);
    }

    void anImportOfUnknownIdsStopsAfterAFewFailures()
    {
        UiFixture fixture(configFile("importmany"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(emptyLibraryCache(fixture.session));
        QStringList ids;
        for (int i = 0; i < 5000; ++i) {
            ids.append(QStringLiteral("x%1").arg(i));
        }
        fixture.server.clearHits();
        QueueSharing *sharing = fixture.playback.sharing();
        QVERIFY(sharing->load(codeOf(ids)));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        const int requests = fixture.server.hits(QStringLiteral("/rest/getSong"));
        QVERIFY2(requests >= QueueSharing::kMaxFailuresInRow, qPrintable(QString::number(requests)));
        QVERIFY2(requests < QueueSharing::kMaxFailuresInRow + QueueSharing::kMaxParallelRequests, qPrintable(QString::number(requests)));
        QVERIFY(requests <= QueueSharing::kMaxLookups);
        QCOMPARE(sharing->found(), 0);
        QCOMPARE(sharing->missing(), 5000);
    }

    void anAnswerThatSaysNothingStopsTheImport()
    {
        UiFixture fixture(configFile("importoffline"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(emptyLibraryCache(fixture.session));
        fixture.server.offline = true;
        QueueSharing *sharing = fixture.playback.sharing();
        QVERIFY(sharing->load(codeOf({QStringLiteral("s0-0-1")})));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Failed);
        QVERIFY(!sharing->errorText().isEmpty());
    }

    void theThreeModesChangeTheLocalQueue()
    {
        UiFixture fixture(configFile("importmodes"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QueueSharing *sharing = fixture.playback.sharing();
        PlayQueueModel *queue = fixture.playback.queue();
        queue->replace({makeSong(0, 1000), makeSong(1, 1000), makeSong(2, 1000)}, 0); // s0-0-0, s0-0-1, s0-0-2
        const auto ids = [queue]() {
            QStringList result;
            for (const Song &song : queue->songs()) {
                result.append(song.id);
            }
            return result;
        };
        const QString code = codeOf({QStringLiteral("s1-0-0"), QStringLiteral("gone"), QStringLiteral("s1-0-1")});

        QVERIFY(sharing->load(code));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QCOMPARE(sharing->apply(QueueSharing::Mode::AddToEnd), QStringLiteral("Added 2 songs. 1 was not available on this server."));
        QCOMPARE(sharing->state(), QueueSharing::State::Idle);
        QCOMPARE(ids(), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")}));

        queue->replace({makeSong(0, 1000), makeSong(1, 1000), makeSong(2, 1000)}, 0);
        QVERIFY(sharing->load(code));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QVERIFY(!sharing->apply(QueueSharing::Mode::AddNext).isEmpty());
        QCOMPARE(ids(), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}));

        QVERIFY(sharing->load(codeOf({QStringLiteral("s2-0-0")})));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QCOMPARE(sharing->apply(QueueSharing::Mode::Replace), QStringLiteral("Added 1 song."));
        QCOMPARE(ids(), (QStringList{QStringLiteral("s2-0-0")}));

        // Nothing happens when the state is not Ready.
        QVERIFY(sharing->apply(QueueSharing::Mode::AddToEnd).isEmpty());
        QCOMPARE(queue->count(), 1);
    }

    void aCodeWithoutAvailableSongsAddsNothing()
    {
        UiFixture fixture(configFile("importnone"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QueueSharing *sharing = fixture.playback.sharing();
        QVERIFY(sharing->load(codeOf({QStringLiteral("nope"), QStringLiteral("nada")})));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QCOMPARE(sharing->found(), 0);
        QVERIFY(sharing->apply(QueueSharing::Mode::AddToEnd).isEmpty());
        QCOMPARE(fixture.playback.queue()->count(), 0);
    }

    void everyErrorHasItsOwnText()
    {
        UiFixture fixture(configFile("importerrors"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QueueSharing *sharing = fixture.playback.sharing();
        fixture.server.clearHits();
        QStringList texts;
        const QString good = codeOf({QStringLiteral("s0-0-1")});
        QString newer = good;
        newer.replace(QLatin1String("queue:1:"), QLatin1String("queue:2:"));
        QString damaged = good;
        damaged[damaged.size() - 3] = damaged.at(damaged.size() - 3) == QLatin1Char('A') ? QLatin1Char('B') : QLatin1Char('A');
        for (const QString &text : {QStringLiteral("hello"), newer, damaged, QString(QStringLiteral("araeplay-queue:1:") + QString(3'000'000, QLatin1Char('A')))}) {
            QVERIFY(!sharing->load(text));
            QCOMPARE(sharing->state(), QueueSharing::State::Failed);
            QVERIFY(!sharing->errorText().isEmpty());
            texts.append(sharing->errorText());
        }
        texts.removeDuplicates();
        QCOMPARE(texts.size(), 4);
        QCOMPARE(sharing->errorText(), QStringLiteral("This queue code is too large."));
        // The ids of a code with a bad id never reach the server.
        QByteArray payload("s0-0-1\n../../x");
        QByteArray data;
        const quint32 sum = QueueCode::crc32(payload);
        for (int shift = 24; shift >= 0; shift -= 8) {
            data.append(char((sum >> shift) & 0xFF));
        }
        data += qCompress(payload, 9);
        QVERIFY(!sharing->load(QStringLiteral("araeplay-queue:1:") + QString::fromLatin1(data.toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals))));
        QCOMPARE(sharing->errorText(), QStringLiteral("This queue code contains a song that is not valid."));
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getSong")), 0);
        // A good code after an error works.
        QVERIFY(sharing->load(good));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
    }

    void theQueueSavesToAFileAndLoadsFromIt()
    {
        UiFixture fixture(configFile("sharefile"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QueueSharing *sharing = fixture.playback.sharing();
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QUrl file = QUrl::fromLocalFile(dir.filePath(QStringLiteral("queue.araeplay-queue")));

        QSignalSpy failed(sharing, &QueueSharing::failed);
        QVERIFY(!sharing->saveToFile(file)); // The queue is empty.
        QCOMPARE(failed.size(), 1);
        fixture.playback.queue()->replace(makeSongs(3, 60'000), 0);
        QVERIFY(sharing->saveToFile(file));
        QFile saved(file.toLocalFile());
        QVERIFY(saved.open(QIODevice::ReadOnly));
        QCOMPARE(QString::fromUtf8(saved.readAll()).trimmed(), sharing->queueCode());
        QVERIFY(!sharing->saveToFile(QUrl::fromLocalFile(dir.filePath(QStringLiteral("no/such/dir/file")))));
        QVERIFY(!sharing->saveToFile(QUrl(QStringLiteral("https://example.invalid/file"))));

        fixture.playback.queue()->replace({makeSong(7, 1000)}, 0);
        QVERIFY(sharing->loadFile(file));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QCOMPARE(sharing->found(), 3);
        QVERIFY(!sharing->loadFile(QUrl::fromLocalFile(dir.filePath(QStringLiteral("missing")))));
        QCOMPARE(sharing->errorText(), QStringLiteral("The file cannot be read."));
        QFile big(dir.filePath(QStringLiteral("big")));
        QVERIFY(big.open(QIODevice::WriteOnly));
        big.write(QByteArray(QueueCode::kMaxFileBytes + 1, 'a'));
        big.close();
        QVERIFY(!sharing->loadFile(QUrl::fromLocalFile(big.fileName())));
        QCOMPARE(sharing->errorText(), QStringLiteral("This queue code is too large."));
    }

    void theDialogReadsACodeShowsTheCountsAndAddsTheSongs()
    {
        UiFixture fixture(configFile("sharedialog"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        showQueue(fixture);
        QQuickWindow *window = fixture.window;
        QQuickItem *button = itemNamed(window, QStringLiteral("queueMenuButton"));
        QObject *menu = button->findChild<QObject *>(QStringLiteral("queueShareMenu"));
        QObject *load = menuItemNamed(fixture.engine, menu, QStringLiteral("queueLoadItem"));
        QVERIFY(QMetaObject::invokeMethod(load, "triggered"));
        QTRY_VERIFY(itemNamed(window, QStringLiteral("queueCodeField")) && itemNamed(window, QStringLiteral("queueCodeField"))->isVisible());
        QQuickItem *field = itemNamed(window, QStringLiteral("queueCodeField"));
        QTest::qWait(600); // The dialog moves while it opens.

        // A damaged code gives the error in the dialog, and the text stays.
        field->setProperty("text", QStringLiteral("araeplay-queue:1:abcdef"));
        QTRY_VERIFY(buttonWithText(window, QStringLiteral("Load")));
        click(window, buttonWithText(window, QStringLiteral("Load")));
        QTRY_VERIFY(itemNamed(window, QStringLiteral("queueImportError"))->isVisible());
        QCOMPARE(itemNamed(window, QStringLiteral("queueImportError"))->property("text").toString(), QStringLiteral("This queue code is damaged. Copy it again from its source."));
        QCOMPARE(field->property("text").toString(), QStringLiteral("araeplay-queue:1:abcdef"));
        QTest::qWait(300);
        save(window, QStringLiteral("share-load-error"));

        // A good code, with line breaks and quotes from a chat.
        QString code = codeOf({QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("gone")});
        code.insert(20, QLatin1String("\r\n"));
        field->setProperty("text", QString(QLatin1String("\"") + code + QLatin1String("\"\n")));
        click(window, buttonWithText(window, QStringLiteral("Load")));
        QTRY_VERIFY(itemNamed(window, QStringLiteral("queueImportSummary"))->isVisible());
        QVERIFY(itemNamed(window, QStringLiteral("queueImportSummary"))->property("text").toString().startsWith(QStringLiteral("2 songs · ")));
        QCOMPARE(itemNamed(window, QStringLiteral("queueImportMissing"))->property("text").toString(), QStringLiteral("1 song is not available on this server."));
        QVERIFY(buttonWithText(window, QStringLiteral("Replace the queue")));
        QVERIFY(buttonWithText(window, QStringLiteral("Add next")));
        QVERIFY(buttonWithText(window, QStringLiteral("Add to end")));
        QTest::qWait(300);
        save(window, QStringLiteral("share-import"));

        click(window, buttonWithText(window, QStringLiteral("Add to end")));
        QTRY_COMPARE(fixture.playback.queue()->count(), 2);
        QTRY_VERIFY(hasText(window, QStringLiteral("Added 2 songs. 1 was not available on this server.")));
        QTRY_VERIFY(!itemNamed(window, QStringLiteral("queueImportSummary")) || !itemNamed(window, QStringLiteral("queueImportSummary"))->isVisible());
    }

    void inAGroupTheImportFollowsTheRulesOfTheMode()
    {
        UiFixture fixture(configFile("sharegroup"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Peer peer(m_peerDirectory, fixture.server);
        QVERIFY(peer.start());
        GroupPlayback *host = peer.playback.group();
        QVERIFY(host->host(QStringLiteral("Mode 1"), QStringLiteral("Mode 1"), GroupMode::Equal));
        host->add(makeSong(0, 60'000));
        GroupPlayback *group = fixture.playback.group();
        QueueSharing *sharing = fixture.playback.sharing();
        group->join(QStringLiteral("127.0.0.1"), host->port(), host->joinKey(), QStringLiteral("Robin"));
        QVERIFY(QTest::qWaitFor([group]() { return group->inGroup(); }, 10'000));
        QTRY_COMPARE(fixture.playback.queue()->count(), 1);

        // Mode 1: a member may add and replace.
        QVERIFY(sharing->canReplace());
        QVERIFY(sharing->load(codeOf({QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")})));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QVERIFY(!sharing->apply(QueueSharing::Mode::AddToEnd).isEmpty());
        QTRY_COMPARE(host->queue()->rowCount(), 3);
        QVERIFY(sharing->load(codeOf({QStringLiteral("s2-0-0")})));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QVERIFY(!sharing->apply(QueueSharing::Mode::Replace).isEmpty());
        QTRY_COMPARE(host->queue()->rowCount(), 1);

        // Mode 2: the songs become suggestions, and the queue cannot be replaced.
        host->setMode(GroupMode::HostControl);
        QTRY_VERIFY(!group->canControl());
        QTRY_VERIFY(!sharing->canReplace());
        QSignalSpy suggested(group, &GroupPlayback::suggested);
        QVERIFY(sharing->load(codeOf({QStringLiteral("s3-0-0"), QStringLiteral("s3-0-1")})));
        QTRY_COMPARE(sharing->state(), QueueSharing::State::Ready);
        QVERIFY(sharing->apply(QueueSharing::Mode::Replace).isEmpty());
        QCOMPARE(sharing->state(), QueueSharing::State::Ready); // Refused: the import stays.
        QVERIFY(sharing->apply(QueueSharing::Mode::AddToEnd).isEmpty()); // The group shows its own message.
        QCOMPARE(suggested.size(), 1);
        QCOMPARE(suggested.constFirst().constFirst().toInt(), 2);
        QTRY_COMPARE(host->suggestionCount(), 2);
        QCOMPARE(host->queue()->rowCount(), 1);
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
        QVERIFY(peer.playback.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::HostControl));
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
        fixture.settings.setColumnWidth(QStringLiteral("SidePanel"), 240);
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
