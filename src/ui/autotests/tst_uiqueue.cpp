// SPDX-License-Identifier: GPL-3.0-or-later
// The queue in the side panel: the length of each song, the time that is left, the clock times, the covers, and the layout while a song plays.
// The test reads and drives the window through properties, invokable methods and signals. It runs in C++ mode and in Rust mode.
#include "uifixture.h"

#if !ARAEPLAY_UI_RUST
#include "core/library/libraryservice.h"
#include "core/library/librarystore.h"
#include "core/queue/queuecode.h"
#include "group/groupplayback.h"
#else
#include "araeplay_desktop/src/queue_sharing.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#endif
#include "groupdevice.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QClipboard>
#include <QJSValue>
#include <QDir>
#include <QFile>
#include <QFileInfo>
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
using Testing::EnumArg;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::setProp;

namespace
{
#if ARAEPLAY_UI_RUST
using CoverProviderBase = CoverArtProvider; // The shim of the Rust window (ui/shim/coverprovider.h).
#else
using CoverProviderBase = CoverArtImageProvider;
#endif

/// The limits of an import. The values are the values of the class QueueSharing and of the Rust core.
constexpr int kShareMaxLookups = 500;
constexpr int kShareMaxParallel = 6;
constexpr int kShareMaxFailuresInRow = 20;

/// Counts the requests for images and gives them to the real provider.
class CountingProvider : public CoverProviderBase
{
public:
#if ARAEPLAY_UI_RUST
    CountingProvider() = default;
#else
    explicit CountingProvider(Session *session)
        : CoverProviderBase(session)
    {
    }
#endif

    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override
    {
        {
            const QMutexLocker locker(&m_mutex);
            m_ids.append(id);
        }
        return CoverProviderBase::requestImageResponse(id, requestedSize);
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

/// A counting provider for the window of the fixture. The C++ provider needs the session of the fixture.
CountingProvider *newCountingProvider(UiFixture &fixture)
{
#if ARAEPLAY_UI_RUST
    Q_UNUSED(fixture);
    return new CountingProvider;
#else
    return new CountingProvider(&fixture.cppOnlySession());
#endif
}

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
bool emptyLibraryCache(UiFixture &fixture)
{
#if ARAEPLAY_UI_RUST
    Q_UNUSED(fixture);
    return Testing::library_prune();
#else
    Session &session = fixture.cppOnlySession();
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
#endif
}

#if ARAEPLAY_UI_RUST
using Sharing = Rust::QueueSharing;
#else
using Sharing = QueueSharing;
#endif

QString codeOf(const QStringList &ids)
{
#if ARAEPLAY_UI_RUST
    ::rust::Vec<::rust::String> raw;
    for (const QString &id : ids) {
        const QByteArray utf8 = id.toUtf8();
        raw.push_back(::rust::String(utf8.constData(), static_cast<size_t>(utf8.size())));
    }
    const ::rust::String encoded = Testing::queue_code_encode(raw);
    return QString::fromUtf8(encoded.data(), static_cast<qsizetype>(encoded.size()));
#else
    return QueueCode::encode(ids);
#endif
}

QString clockText(const QDateTime &start, qint64 offsetMs)
{
    return QLocale().toString(start.addMSecs(offsetMs).time(), QLocale::ShortFormat);
}

/// The rows after the row "current", in order. The count is the count of the rows of the queue.
QList<int> rowsAfter(int current, int count)
{
    QList<int> rows;
    for (int row = current + 1; row < count; ++row) {
        rows.append(row);
    }
    return rows;
}

/// The parts of the playback object. QML reaches them with the properties of the same name.
QObject *scheduleOf(UiFixture &fixture)
{
    return child(fixture.playbackObject(), "schedule");
}

QObject *sharingOf(UiFixture &fixture)
{
    return child(fixture.playbackObject(), "sharing");
}

QObject *groupOf(UiFixture &fixture)
{
    return child(fixture.playbackObject(), "group");
}

/// The state of an import as a number (the value of the enum class QueueSharing::State).
int sharingState(QObject *sharing)
{
    return prop<QVariant>(sharing, "state").toInt();
}

/// The song at a row of a queue. The row is read from the object of the queue, so the same code works in both modes.
Song songAt(QObject *queue, int row)
{
    return invokeR<QVariant>(queue, "item", row).value<Song>();
}

/// The ids of the songs of a queue, in the order of the rows.
QStringList idsOf(QObject *queue)
{
    QStringList ids;
    const int count = prop<int>(queue, "count");
    for (int row = 0; row < count; ++row) {
        ids.append(songAt(queue, row).id);
    }
    return ids;
}

/// The cache file of a cover for a size. The file is in the cache of the session.
QString coverCachePath(UiFixture &fixture, const QString &id, int size)
{
#if ARAEPLAY_UI_RUST
    Q_UNUSED(fixture);
    const QByteArray bytes = id.toUtf8();
    const ::rust::String raw = Testing::cover_cache_path(::rust::Str(bytes.constData(), static_cast<size_t>(bytes.size())), size);
    return QString::fromUtf8(raw.data(), static_cast<qsizetype>(raw.size()));
#else
    return fixture.cppOnlySession().coverArtCache()->cachePath(id, size);
#endif
}

/// Play the songs from the row "row" through the playback object, as the window does. The C++ and the Rust playback take the same list.
void playSongsFromList(QObject *playback, const QList<Song> &songs, int row)
{
    QVariantList values;
    for (const Song &song : songs) {
        values.append(QVariant::fromValue(song));
    }
    invoke(playback, "playSongList", values, row);
}

#if ARAEPLAY_UI_RUST
/// The text of the feed: the id and the length of each song, as "id:milliseconds", separated by commas. The feed has no artist and no cover.
QString feedSpec(const QList<Song> &songs)
{
    QStringList items;
    for (const Song &song : songs) {
        items.append(QStringLiteral("%1:%2").arg(song.id).arg(song.durationMs));
    }
    return items.join(QLatin1Char(','));
}

/// Send the play order of the feed: the rows that play after the current row, in order.
void feedPlayOrder(const QList<int> &rows)
{
    QStringList texts;
    for (const int row : rows) {
        texts.append(QString::number(row));
    }
    const std::string spec = texts.join(QLatin1Char(',')).toStdString();
    Testing::play_queue_feed_order(::rust::Str(spec));
}
#endif

/// Show the songs in the view of the queue, with the row "current" as the current row. The C++ queue takes the songs. The Rust window takes
/// them from the feed of the view: the songs, the current row, the shuffle, and the play order "upcoming". The default play order is the rows
/// after the current row. The function gives the play order in both modes, so a test checks the same order in both.
QList<int> setViewQueue(QObject *queue, const QList<Song> &songs, int current, bool shuffle = false, const QList<int> &upcoming = {})
{
#if ARAEPLAY_UI_RUST
    const QList<int> order = upcoming.isEmpty() ? rowsAfter(current, songs.size()) : upcoming;
    const std::string spec = feedSpec(songs).toStdString();
    Testing::play_queue_feed_reset(::rust::Str(spec));
    Testing::play_queue_feed_player(current, shuffle, 0);
    feedPlayOrder(order);
    Q_UNUSED(queue);
    return order;
#else
    PlayQueueModel *model = static_cast<PlayQueueModel *>(queue);
    model->replace(songs, current);
    if (shuffle) {
        model->setShuffle(true);
    }
    return model->upcomingRows();
#endif
}

/// Make the row "row" the current row of the view. The C++ model only moves the cursor. The Rust window plays the row, so the feed sends
/// the play order after it.
void setCurrentRow(QObject *queue, int row)
{
#if ARAEPLAY_UI_RUST
    Testing::play_queue_feed_player(row, false, 0);
    feedPlayOrder(rowsAfter(row, prop<int>(queue, "count")));
#else
    static_cast<PlayQueueModel *>(queue)->setCurrentIndex(row);
#endif
}
} // namespace

class TestUiQueue : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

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
        // The core sends its own first state after it starts. The fed state must come after that state, so wait for the server first.
        QVERIFY(fixture.connectToServer());
        QObject *schedule = scheduleOf(fixture);
        const QDateTime start(QDate(2026, 11, 7), QTime(21, 0, 0));
        cppOnlySetScheduleClock(schedule, start.toMSecsSinceEpoch());
        QObject *queue = fixture.queueObject();
        setViewQueue(queue, {makeSong(0, 200'000), makeSong(1, 180'000), makeSong(2, 60'000)}, 0);

        // The Rust window takes the view through its event loop. The first check waits. The C++ queue answers at once.
        QTRY_COMPARE(prop<qint64>(schedule, "totalMs"), 440'000);
        QCOMPARE(prop<qint64>(schedule, "remainingMs"), 440'000);
        QVERIFY(prop<bool>(schedule, "lengthsComplete"));
        QCOMPARE(prop<QString>(schedule, "totalText"), QStringLiteral("0:07:20"));
        QCOMPARE(invokeR<QString>(schedule, "startText", 0), i18nc("@info the song plays now", "now"));
        QCOMPARE(invokeR<QString>(schedule, "startText", 1), clockText(start, 200'000));
        QCOMPARE(invokeR<QString>(schedule, "startText", 2), clockText(start, 380'000));
        QCOMPARE(invokeR<QString>(schedule, "lengthText", 1), QStringLiteral("3:00"));

        // The songs before the current song do not play again.
        setCurrentRow(queue, 1);
        QTRY_COMPARE(prop<qint64>(schedule, "remainingMs"), 240'000);
        QCOMPARE(prop<qint64>(schedule, "totalMs"), 440'000);
        QVERIFY(invokeR<QString>(schedule, "startText", 0).isEmpty());
        QCOMPARE(invokeR<QString>(schedule, "startText", 2), clockText(start, 180'000));
        QCOMPARE(invokeR<QString>(schedule, "startText", 7), QString());
    }

    void theScheduleFollowsThePlayOrderOfTheShuffle()
    {
        UiFixture fixture(configFile("shuffle"));
        QVERIFY(fixture.load());
        // The core sends its own first state after it starts. The fed state must come after that state, so wait for the server first.
        QVERIFY(fixture.connectToServer());
        QObject *schedule = scheduleOf(fixture);
        QObject *queue = fixture.queueObject();
        const QList<int> order = setViewQueue(queue, {makeSong(0, 10'000), makeSong(1, 20'000), makeSong(2, 40'000), makeSong(3, 80'000)}, 0, true,
                                              {3, 1, 2});
        QCOMPARE(order.size(), 3);
        // The Rust window takes the play order through its event loop. The first check waits.
        QTRY_COMPARE(invokeR<qint64>(schedule, "startOffsetMs", order.first()), qint64(10'000));
        qint64 offset = 10'000;
        for (const int row : order) {
            QCOMPARE(invokeR<qint64>(schedule, "startOffsetMs", row), offset);
            offset += songAt(queue, row).durationMs;
        }
        QCOMPARE(prop<qint64>(schedule, "remainingMs"), 150'000);
    }

    void aSongWithoutLengthMakesTheSumsLowerLimits()
    {
        UiFixture fixture(configFile("unknown"));
        QVERIFY(fixture.load());
        // The core sends its own first state after it starts. The fed state must come after that state, so wait for the server first.
        QVERIFY(fixture.connectToServer());
        QObject *schedule = scheduleOf(fixture);
        setViewQueue(fixture.queueObject(), {makeSong(0, 60'000), makeSong(1, 0)}, 0);
        QTRY_VERIFY(!prop<bool>(schedule, "lengthsComplete"));
        QCOMPARE(prop<QString>(schedule, "totalText"), QStringLiteral("0:01:00+"));
        QCOMPARE(prop<QString>(schedule, "remainingText"), QStringLiteral("0:01:00+"));
        QVERIFY(invokeR<QString>(schedule, "lengthText", 1).isEmpty());
    }

    void theFooterShowsTheCountAndTheTimeThatIsLeft()
    {
        UiFixture fixture(configFile("footer"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        showQueue(fixture);
        QVERIFY(!itemNamed(fixture.window, QStringLiteral("queueFooter"))->isVisible());

        setViewQueue(fixture.queueObject(), {makeSong(0, 200'000)}, 0);
        QTRY_VERIFY(itemNamed(fixture.window, QStringLiteral("queueFooter"))->isVisible());
        QQuickItem *summary = itemNamed(fixture.window, QStringLiteral("queueSummary"));
        QVERIFY(summary);
        // The Rust window takes the view through its event loop. The first text waits. The C++ text is set at once.
        QTRY_COMPARE(summary->property("text").toString(), i18np("%1 song · %2 left", "%1 songs · %2 left", 1, QStringLiteral("0:03:20")));
        setViewQueue(fixture.queueObject(), makeSongs(3, 200'000), 0);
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
            cppOnlySetScheduleClock(scheduleOf(fixture), -1);
            setViewQueue(fixture.queueObject(), {makeSong(0, 200'000), makeSong(1, 185'000), makeSong(2, 60'000)}, 0);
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
            QVERIFY(!prop<bool>(fixture.settingsObject(), "queueClockTimes"));
            const QPoint point = toggle->mapToScene(QPointF(toggle->width() / 2, toggle->height() / 2)).toPoint();
            QTest::mouseClick(fixture.window, Qt::LeftButton, Qt::NoModifier, point);
            QTRY_VERIFY(prop<bool>(fixture.settingsObject(), "queueClockTimes"));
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
        QVERIFY(again.load());
        QVERIFY(prop<bool>(again.settingsObject(), "queueClockTimes"));
    }

    void theLayoutStaysStillWhileASongPlays()
    {
        UiFixture fixture(configFile("layout"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        showQueue(fixture);
        QObject *controller = fixture.controllerObject();
        playSongsFromList(fixture.playbackObject(), makeSongs(6, 12'000), 0);
        setProp(controller, "volume", 0);
        QTRY_VERIFY(prop<bool>(controller, "playing"));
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
            const qint64 startPosition = prop<qint64>(controller, "positionMs");
            // About 2.5 seconds in turns of 5 ms: the digits of the time that is left change two times.
            for (int turn = 0; turn < 500; ++turn) {
                QTest::qWait(5);
                QCOMPARE(snapshot(), first);
            }
            QVERIFY(prop<qint64>(controller, "positionMs") > startPosition + 1000);
        }
    }

    void onlyTheRowsInViewRequestACover()
    {
        UiFixture fixture(configFile("thumbs"));
        auto *provider = newCountingProvider(fixture);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        showQueue(fixture);
        // The feed has no cover art, so the songs go to the core. The core sends them to the view.
        playSongsFromList(fixture.playbackObject(), makeSongs(500, 180'000, QStringLiteral("thumb-")), 0);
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

        setViewQueue(fixture.queueObject(), makeSongs(3, 60'000), 0);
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
        setViewQueue(fixture.queueObject(), makeSongs(4, 60'000), 0);
        QObject *menu = itemNamed(fixture.window, QStringLiteral("queueMenuButton"))->findChild<QObject *>(QStringLiteral("queueShareMenu"));
        QObject *copy = menuItemNamed(fixture.engine, menu, QStringLiteral("queueCopyCodeItem"));
        // The Rust window takes the view through its event loop. The item is enabled after the songs arrive.
        QTRY_VERIFY(copy->property("enabled").toBool());
        QGuiApplication::clipboard()->clear();
        QTest::failOnWarning(QRegularExpression(QStringLiteral("is not a function")));
        QVERIFY(QMetaObject::invokeMethod(copy, "triggered"));
        QTRY_VERIFY(QGuiApplication::clipboard()->text().startsWith(QLatin1String("araeplay-queue:1:")));
        QTRY_VERIFY(hasText(fixture.window, QStringLiteral("Queue code copied")));
#if ARAEPLAY_UI_RUST
        const QByteArray codeUtf8 = QGuiApplication::clipboard()->text().toUtf8();
        const ::rust::Str codeStr(codeUtf8.constData(), static_cast<size_t>(codeUtf8.size()));
        QVERIFY(Testing::queue_code_decode_ok(codeStr));
        QStringList decodedIds;
        for (const auto &rawId : Testing::queue_code_decode_ids(codeStr)) {
            decodedIds.append(QString::fromUtf8(rawId.data(), static_cast<qsizetype>(rawId.size())));
        }
        QCOMPARE(decodedIds, (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-0")}));
#else
        const QueueCode::Decoded decoded = QueueCode::decode(QGuiApplication::clipboard()->text());
        QVERIFY(decoded.ok());
        QCOMPARE(decoded.ids, (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-0")}));
#endif
        // The code holds the ids and nothing else.
        QVERIFY(!QGuiApplication::clipboard()->text().contains(fixture.server.user));
        QVERIFY(!QGuiApplication::clipboard()->text().contains(QStringLiteral("127.0.0.1")));
    }

    void anImportFromTheCacheNeedsNoRequestAndCountsTheUnknownIds()
    {
        UiFixture fixture(configFile("importcache"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QObject *sharing = sharingOf(fixture);
        fixture.server.clearHits();
        QVERIFY(invokeR<bool>(sharing, "load", codeOf({QStringLiteral("s0-0-1"), QStringLiteral("nope"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1")})));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QCOMPARE(prop<int>(sharing, "found"), 3);
        QCOMPARE(prop<int>(sharing, "missing"), 1);
        QCOMPARE(prop<int>(sharing, "total"), 3);
        QVERIFY(prop<QString>(sharing, "summaryText").startsWith(QStringLiteral("3 songs · ")));
        QCOMPARE(prop<QString>(sharing, "missingText"), QStringLiteral("1 song is not available on this server."));
        // Only the id that the cache does not hold goes to the server.
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getSong")), 1);
    }

    void anImportAsksTheServerForSongsThatTheCacheLacks()
    {
        UiFixture fixture(configFile("importserver"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(emptyLibraryCache(fixture));
        QObject *sharing = sharingOf(fixture);
        QStringList ids{QStringLiteral("s0-0-1"), QStringLiteral("s1-0-2")};
        for (int i = 0; i < 15; ++i) {
            ids.append(QStringLiteral("x%1").arg(i));
        }
        fixture.server.clearHits();
        QVERIFY(invokeR<bool>(sharing, "load", codeOf(ids)));
        QCOMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Resolving));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getSong")), 17);
        QCOMPARE(prop<int>(sharing, "resolved"), 17);
        QCOMPARE(prop<int>(sharing, "found"), 2);
        QCOMPARE(prop<int>(sharing, "missing"), 15);
        // The songs keep the order of the code, and they are complete songs.
        const QString message = invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::AddToEnd});
        QVERIFY(message.contains(QStringLiteral("Added 2 songs.")));
        QObject *queue = fixture.queueObject();
        QTRY_COMPARE(prop<int>(queue, "count"), 2);
        QTRY_COMPARE(songAt(queue, 0).id, QStringLiteral("s0-0-1"));
        QCOMPARE(songAt(queue, 1).id, QStringLiteral("s1-0-2"));
        QVERIFY(!songAt(queue, 1).title.isEmpty());
    }

    void anImportAsksTheServerForAtMostTheLimitOfIds()
    {
        UiFixture fixture(configFile("importlimit"), 10, 10, 6);
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(emptyLibraryCache(fixture));
        QStringList ids;
        for (int artist = 0; artist < 10; ++artist) {
            for (int album = 0; album < 10; ++album) {
                for (int song = 0; song < 6; ++song) {
                    ids.append(QStringLiteral("s%1-%2-%3").arg(artist).arg(album).arg(song));
                }
            }
        }
        QCOMPARE(ids.size(), 600);
        QVERIFY(kShareMaxLookups < ids.size());
        fixture.server.clearHits();
        QObject *sharing = sharingOf(fixture);
        QVERIFY(invokeR<bool>(sharing, "load", codeOf(ids)));
        QTRY_COMPARE_WITH_TIMEOUT(sharingState(sharing), static_cast<int>(Sharing::State::Ready), 30'000);
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getSong")), kShareMaxLookups);
        QCOMPARE(prop<int>(sharing, "found"), kShareMaxLookups);
        // The ids beyond the limit count as not available.
        QCOMPARE(prop<int>(sharing, "missing"), 100);
    }

    void anImportOfUnknownIdsStopsAfterAFewFailures()
    {
        UiFixture fixture(configFile("importmany"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(emptyLibraryCache(fixture));
        QStringList ids;
        for (int i = 0; i < 5000; ++i) {
            ids.append(QStringLiteral("x%1").arg(i));
        }
        fixture.server.clearHits();
        QObject *sharing = sharingOf(fixture);
        QVERIFY(invokeR<bool>(sharing, "load", codeOf(ids)));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        const int requests = fixture.server.hits(QStringLiteral("/rest/getSong"));
        QVERIFY2(requests >= kShareMaxFailuresInRow, qPrintable(QString::number(requests)));
        QVERIFY2(requests < kShareMaxFailuresInRow + kShareMaxParallel, qPrintable(QString::number(requests)));
        QVERIFY(requests <= kShareMaxLookups);
        QCOMPARE(prop<int>(sharing, "found"), 0);
        QCOMPARE(prop<int>(sharing, "missing"), 5000);
    }

    void anAnswerThatSaysNothingStopsTheImport()
    {
        UiFixture fixture(configFile("importoffline"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(emptyLibraryCache(fixture));
        fixture.server.offline = true;
        QObject *sharing = sharingOf(fixture);
        QVERIFY(invokeR<bool>(sharing, "load", codeOf({QStringLiteral("s0-0-1")})));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Failed));
        QVERIFY(!prop<QString>(sharing, "errorText").isEmpty());
    }

    void theThreeModesChangeTheLocalQueue()
    {
        UiFixture fixture(configFile("importmodes"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QObject *sharing = sharingOf(fixture);
        QObject *queue = fixture.queueObject();
        QObject *playback = fixture.playbackObject();
        const QStringList seeded{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")};
        playSongsFromList(playback, {makeSong(0, 1000), makeSong(1, 1000), makeSong(2, 1000)}, 0); // s0-0-0, s0-0-1, s0-0-2
        QTRY_COMPARE(idsOf(queue), seeded);
        const QString code = codeOf({QStringLiteral("s1-0-0"), QStringLiteral("gone"), QStringLiteral("s1-0-1")});

        QVERIFY(invokeR<bool>(sharing, "load", code));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QCOMPARE(invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::AddToEnd}), QStringLiteral("Added 2 songs. 1 was not available on this server."));
        QCOMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Idle));
        QTRY_COMPARE(idsOf(queue), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2"), QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")}));

        playSongsFromList(playback, {makeSong(0, 1000), makeSong(1, 1000), makeSong(2, 1000)}, 0);
        QTRY_COMPARE(idsOf(queue), seeded);
        QVERIFY(invokeR<bool>(sharing, "load", code));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QVERIFY(!invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::AddNext}).isEmpty());
        QTRY_COMPARE(idsOf(queue), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}));

        QVERIFY(invokeR<bool>(sharing, "load", codeOf({QStringLiteral("s2-0-0")})));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QCOMPARE(invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::Replace}), QStringLiteral("Added 1 song."));
        QTRY_COMPARE(idsOf(queue), (QStringList{QStringLiteral("s2-0-0")}));

        // Nothing happens when the state is not Ready.
        QVERIFY(invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::AddToEnd}).isEmpty());
        QCOMPARE(prop<int>(queue, "count"), 1);
    }

    void aCodeWithoutAvailableSongsAddsNothing()
    {
        UiFixture fixture(configFile("importnone"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QObject *sharing = sharingOf(fixture);
        QVERIFY(invokeR<bool>(sharing, "load", codeOf({QStringLiteral("nope"), QStringLiteral("nada")})));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QCOMPARE(prop<int>(sharing, "found"), 0);
        QVERIFY(invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::AddToEnd}).isEmpty());
        QCOMPARE(prop<int>(fixture.queueObject(), "count"), 0);
    }

    void everyErrorHasItsOwnText()
    {
        UiFixture fixture(configFile("importerrors"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QObject *sharing = sharingOf(fixture);
        fixture.server.clearHits();
        QStringList texts;
        const QString good = codeOf({QStringLiteral("s0-0-1")});
        QString newer = good;
        newer.replace(QLatin1String("queue:1:"), QLatin1String("queue:2:"));
        QString damaged = good;
        damaged[damaged.size() - 3] = damaged.at(damaged.size() - 3) == QLatin1Char('A') ? QLatin1Char('B') : QLatin1Char('A');
        for (const QString &text : {QStringLiteral("hello"), newer, damaged, QString(QStringLiteral("araeplay-queue:1:") + QString(3'000'000, QLatin1Char('A')))}) {
            QVERIFY(!invokeR<bool>(sharing, "load", text));
            QCOMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Failed));
            QVERIFY(!prop<QString>(sharing, "errorText").isEmpty());
            texts.append(prop<QString>(sharing, "errorText"));
        }
        texts.removeDuplicates();
        QCOMPARE(texts.size(), 4);
        QCOMPARE(prop<QString>(sharing, "errorText"), QStringLiteral("This queue code is too large."));
        // The ids of a code with a bad id never reach the server.
        QByteArray payload("s0-0-1\n../../x");
        QByteArray data;
#if ARAEPLAY_UI_RUST
        const quint32 sum = Testing::queue_code_crc32(
            ::rust::Slice<const std::uint8_t>(reinterpret_cast<const std::uint8_t *>(payload.constData()), static_cast<size_t>(payload.size())));
#else
        const quint32 sum = QueueCode::crc32(payload);
#endif
        for (int shift = 24; shift >= 0; shift -= 8) {
            data.append(char((sum >> shift) & 0xFF));
        }
        data += qCompress(payload, 9);
        // The sum is a QString, not a QStringBuilder: the call finds the method by the type of the argument.
        QVERIFY(!invokeR<bool>(sharing, "load", QString(QStringLiteral("araeplay-queue:1:") + QString::fromLatin1(data.toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals)))));
        QCOMPARE(prop<QString>(sharing, "errorText"), QStringLiteral("This queue code contains a song that is not valid."));
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getSong")), 0);
        // A good code after an error works.
        QVERIFY(invokeR<bool>(sharing, "load", good));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
    }

    void theQueueSavesToAFileAndLoadsFromIt()
    {
        UiFixture fixture(configFile("sharefile"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QObject *sharing = sharingOf(fixture);
        QObject *queue = fixture.queueObject();
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QUrl file = QUrl::fromLocalFile(dir.filePath(QStringLiteral("queue.araeplay-queue")));

        QSignalSpy failed(sharing, SIGNAL(failed(QString)));
        QVERIFY(!invokeR<bool>(sharing, "saveToFile", file)); // The queue is empty.
        QCOMPARE(failed.size(), 1);
        setViewQueue(queue, makeSongs(3, 60'000), 0);
        QTRY_COMPARE(prop<int>(queue, "count"), 3);
        QVERIFY(invokeR<bool>(sharing, "saveToFile", file));
        QFile saved(file.toLocalFile());
        QVERIFY(saved.open(QIODevice::ReadOnly));
        QCOMPARE(QString::fromUtf8(saved.readAll()).trimmed(), invokeR<QString>(sharing, "queueCode"));
        QVERIFY(!invokeR<bool>(sharing, "saveToFile", QUrl::fromLocalFile(dir.filePath(QStringLiteral("no/such/dir/file")))));
        QVERIFY(!invokeR<bool>(sharing, "saveToFile", QUrl(QStringLiteral("https://example.invalid/file"))));

        setViewQueue(queue, {makeSong(7, 1000)}, 0);
        QVERIFY(invokeR<bool>(sharing, "loadFile", file));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QCOMPARE(prop<int>(sharing, "found"), 3);
        QVERIFY(!invokeR<bool>(sharing, "loadFile", QUrl::fromLocalFile(dir.filePath(QStringLiteral("missing")))));
        QCOMPARE(prop<QString>(sharing, "errorText"), QStringLiteral("The file cannot be read."));
        QFile big(dir.filePath(QStringLiteral("big")));
        QVERIFY(big.open(QIODevice::WriteOnly));
#if ARAEPLAY_UI_RUST
        big.write(QByteArray(static_cast<qsizetype>(Testing::queue_code_max_file_bytes() + 1), 'a'));
#else
        big.write(QByteArray(QueueCode::kMaxFileBytes + 1, 'a'));
#endif
        big.close();
        QVERIFY(!invokeR<bool>(sharing, "loadFile", QUrl::fromLocalFile(big.fileName())));
        QCOMPARE(prop<QString>(sharing, "errorText"), QStringLiteral("This queue code is too large."));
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
        QTRY_COMPARE(prop<int>(fixture.queueObject(), "count"), 2);
        QTRY_VERIFY(hasText(window, QStringLiteral("Added 2 songs. 1 was not available on this server.")));
        QTRY_VERIFY(!itemNamed(window, QStringLiteral("queueImportSummary")) || !itemNamed(window, QStringLiteral("queueImportSummary"))->isVisible());
    }

    void inAGroupTheImportFollowsTheRulesOfTheMode()
    {
        UiFixture fixture(configFile("sharegroup"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        Testing::MemoryCredentialStore credentials;
        Testing::CppDevice peer(fixture.server, credentials);
        QVERIFY(peer.waitReady());
        auto *host = peer.group();
        QVERIFY(host->host(QStringLiteral("Mode 1"), QStringLiteral("Mode 1"), GroupMode::Equal));
        host->add(makeSong(0, 60'000));
        QObject *group = groupOf(fixture);
        QObject *sharing = sharingOf(fixture);
        QObject *queue = fixture.queueObject();
        invoke(group, "join", QStringLiteral("127.0.0.1"), host->port(), host->joinKey(), QStringLiteral("Robin"));
        QVERIFY(QTest::qWaitFor([group]() { return prop<bool>(group, "inGroup"); }, 10'000));
        QTRY_COMPARE(prop<int>(queue, "count"), 1);

        // Mode 1: a member may add and replace.
        QVERIFY(prop<bool>(sharing, "canReplace"));
        QVERIFY(invokeR<bool>(sharing, "load", codeOf({QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1")})));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QVERIFY(!invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::AddToEnd}).isEmpty());
        QTRY_COMPARE(host->queue()->rowCount(), 3);
        QVERIFY(invokeR<bool>(sharing, "load", codeOf({QStringLiteral("s2-0-0")})));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QVERIFY(!invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::Replace}).isEmpty());
        QTRY_COMPARE(host->queue()->rowCount(), 1);

        // Mode 2: the songs become suggestions, and the queue cannot be replaced.
        host->setMode(GroupMode::HostControl);
        QTRY_VERIFY(!prop<bool>(group, "canControl"));
        QTRY_VERIFY(!prop<bool>(sharing, "canReplace"));
        QSignalSpy suggested(group, SIGNAL(suggested(int)));
        QVERIFY(invokeR<bool>(sharing, "load", codeOf({QStringLiteral("s3-0-0"), QStringLiteral("s3-0-1")})));
        QTRY_COMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready));
        QVERIFY(invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::Replace}).isEmpty());
        QCOMPARE(sharingState(sharing), static_cast<int>(Sharing::State::Ready)); // Refused: the import stays.
        QVERIFY(invokeR<QString>(sharing, "apply", EnumArg{"Mode", Sharing::Mode::AddToEnd}).isEmpty()); // The group shows its own message.
        // The group sends the signal after the core answers.
        QTRY_COMPARE(suggested.size(), 1);
        QCOMPARE(suggested.constFirst().constFirst().toInt(), 2);
        QTRY_COMPARE(host->suggestionCount(), 2);
        QCOMPARE(host->queue()->rowCount(), 1);
    }

    void aSongInAGroupWithoutCoverIdShowsTheCoverOfItsSongId()
    {
        UiFixture fixture(configFile("groupcover"));
        auto *provider = newCountingProvider(fixture);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        fixture.window->resize(1000, 700);
        Testing::MemoryCredentialStore credentials;
        Testing::CppDevice peer(fixture.server, credentials);
        QVERIFY(peer.waitReady());
        QVERIFY(peer.group()->host(QStringLiteral("Sam’s group"), QStringLiteral("Sam"), GroupMode::HostControl));
        Song song = makeSong(1, 123'000);
        song.coverArtId.clear(); // The group item has no cover art id.
        peer.group()->add(song);
        Song other = makeSong(2, 77'000);
        other.coverArtId.clear();
        peer.group()->add(other);
        QObject *group = groupOf(fixture);
        QObject *queue = fixture.queueObject();
        invoke(group, "join", QStringLiteral("127.0.0.1"), peer.group()->port(), peer.group()->joinKey(), QStringLiteral("Robin"));
        QVERIFY(QTest::qWaitFor([group]() { return prop<bool>(group, "inGroup"); }, 10'000));
        QTRY_COMPARE(prop<int>(queue, "count"), 2);

        // The song of the player has the length and the cover of the id of the song.
        QCOMPARE(songAt(queue, 0).durationMs, 123'000);
        QCOMPARE(songAt(queue, 0).coverArtKey(), QStringLiteral("s0-0-1"));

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
        QTRY_VERIFY(QFileInfo(coverCachePath(fixture, QStringLiteral("s0-0-1"), 64)).exists()
                    || QFileInfo(coverCachePath(fixture, QStringLiteral("s0-0-1"), 128)).exists());
        save(fixture.window, QStringLiteral("queue-group"));

        // The bar shows the cover of the current song too.
        QVERIFY(peer.group()->queue()->rowCount() == 2);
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
