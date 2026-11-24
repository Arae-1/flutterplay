// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the Statistics page. The tests use the real QML of the application with the fake server on the offscreen platform.
#include "uifixture.h"

#include "araeplay_desktop/src/play_history_model.cxxqt.h"
#if !ARAEPLAY_UI_RUST
#include "core/library/playhistorystore.h"
#endif

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDateTime>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::propOr;
using Testing::setProp;
using Testing::waitForProp;

class TestUiStats : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    QString configFile(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

    static QList<QQuickItem *> itemsBelow(QQuickItem *root)
    {
        QList<QQuickItem *> items;
        if (!root) {
            return items;
        }
        for (QQuickItem *child : root->childItems()) {
            items.append(child);
            items.append(itemsBelow(child));
        }
        return items;
    }

    static QList<QQuickItem *> itemsNamed(QQuickItem *root, const QString &name)
    {
        QList<QQuickItem *> result;
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->objectName() == name) {
                result.append(item);
            }
        }
        return result;
    }

    static QQuickItem *itemNamed(QQuickItem *root, const QString &name)
    {
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    static QQuickItem *currentPage(QQuickWindow *window)
    {
        auto *stack = window->property("pageStack").value<QObject *>();
        return qobject_cast<QQuickItem *>(stack->property("currentItem").value<QObject *>());
    }

    static QString sectionOf(QQuickWindow *window)
    {
        return window->property("currentSection").toString();
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    static Song songOf(const QString &id,
                       const QString &title,
                       const QString &artistId,
                       const QString &artistName,
                       const QString &albumId,
                       const QString &albumName,
                       qint64 durationMs = 180'000)
    {
        Song song;
        song.id = id;
        song.title = title;
        song.artistId = artistId;
        song.artistName = artistName;
        song.albumId = albumId;
        song.albumName = albumName;
        song.durationMs = durationMs;
        return song;
    }

    /// The library service of the session is a C++ only member: QML cannot run a function in the store.
    static void cppOnlyAddPlays(UiFixture &fixture, const QList<QPair<Song, qint64>> &plays)
    {
#if ARAEPLAY_UI_RUST
        for (const auto &play : plays) {
            const std::string songId = play.first.id.toStdString();
            const std::string title = play.first.title.toStdString();
            const std::string artistId = play.first.artistId.toStdString();
            const std::string artistName = play.first.artistName.toStdString();
            const std::string albumId = play.first.albumId.toStdString();
            const std::string albumName = play.first.albumName.toStdString();
            QVERIFY(Testing::history_add_play(::rust::Str(songId),
                                              ::rust::Str(title),
                                              ::rust::Str(artistId),
                                              ::rust::Str(artistName),
                                              ::rust::Str(albumId),
                                              ::rust::Str(albumName),
                                              play.first.durationMs,
                                              play.second));
        }
        QVERIFY(Testing::library_notify());
#else
        bool done = false;
        fixture.cppOnlySession().library()->run<bool>(
            [plays](LibraryStore &store) {
                bool ok = true;
                for (const auto &play : plays) {
                    ok = PlayHistoryStore(store).add(play.first, play.second) && ok;
                }
                return ok;
            },
            &fixture.cppOnlySession(),
            [&done, library = fixture.cppOnlySession().library()](bool) {
                library->notifyChanged();
                done = true;
            });
        QVERIFY(QTest::qWaitFor([&done]() { return done; }, 5000));
#endif
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
        QVERIFY(m_config.isValid());
    }

    void sidebarEntryOpensStatsAndEmptyStateShowsPlaceholder()
    {
        UiFixture fixture(configFile("empty"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());

        fixture.engine.globalObject().setProperty(QStringLiteral("testWindow"), fixture.engine.newQObject(fixture.window));
        const QJSValue names = fixture.engine.evaluate(QStringLiteral(
            "testWindow.globalDrawer.actions.filter(function(a) { return !a.separator; }).map(function(a) { return a.text; }).join('|')"));
        QVERIFY(names.toString().contains(QStringLiteral("History|Statistics|Listen together")));

        fixture.engine.evaluate(QStringLiteral("testWindow.globalDrawer.actions.filter(function(a) { return a.text === 'Statistics'; })[0].trigger()"));
        QCOMPARE(sectionOf(fixture.window), QStringLiteral("StatsPage"));

        QQuickItem *page = currentPage(fixture.window);
        QVERIFY(page);
        QQuickItem *placeholder = nullptr;
        QTRY_VERIFY((placeholder = itemNamed(page, QStringLiteral("statsPlaceholder"))) != nullptr);
        QCOMPARE(placeholder->property("text").toString(), QStringLiteral("No plays recorded yet"));
        QCOMPARE(prop<int>(fixture.listeningStatsObject(), "totalPlays"), 0);
    }

    void summaryChartTopListsPeriodAndLinksWork()
    {
        UiFixture fixture(configFile("populated"));
        QVERIFY(fixture.load());
        fixture.window->resize(1200, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());

        const QDateTime now = QDateTime::currentDateTime();
        const Song s1 = songOf(QStringLiteral("s0-0-0"), QStringLiteral("Song 0000-0-00"), QStringLiteral("ar0"), QStringLiteral("Artist 0000"), QStringLiteral("al0-0"), QStringLiteral("Album 0000-0"), 120'000);
        const Song s2 = songOf(QStringLiteral("s1-0-0"), QStringLiteral("Song 0001-0-00"), QStringLiteral("ar1"), QStringLiteral("Artist 0001"), QStringLiteral("al1-0"), QStringLiteral("Album 0001-0"), 180'000);

        cppOnlyAddPlays(fixture,
                 {
                     {s1, now.toMSecsSinceEpoch()},
                     {s1, now.addDays(-2).toMSecsSinceEpoch()},
                     {s2, now.addDays(-40).toMSecsSinceEpoch()},
                 });

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("StatsPage"))));
        QQuickItem *page = currentPage(fixture.window);
        QVERIFY(page);

        QQuickItem *totalPlaysLabel = nullptr;
        QTRY_VERIFY((totalPlaysLabel = itemNamed(page, QStringLiteral("totalPlaysValue"))) != nullptr);
        QCOMPARE(totalPlaysLabel->property("text").toString(), QStringLiteral("3"));
        QCOMPARE(itemNamed(page, QStringLiteral("uniqueArtistsValue"))->property("text").toString(), QStringLiteral("2"));
        QCOMPARE(itemNamed(page, QStringLiteral("uniqueAlbumsValue"))->property("text").toString(), QStringLiteral("2"));
        QCOMPARE(itemNamed(page, QStringLiteral("uniqueSongsValue"))->property("text").toString(), QStringLiteral("2"));

        // Daily chart renders bars.
        QTRY_VERIFY(itemsNamed(page, QStringLiteral("dailyBarItem")).size() >= 2);

        // Top lists are populated.
        QTRY_COMPARE(itemsNamed(page, QStringLiteral("topArtistRow")).size(), 2);
        QTRY_COMPARE(itemsNamed(page, QStringLiteral("topAlbumRow")).size(), 2);
        QTRY_COMPARE(itemsNamed(page, QStringLiteral("topSongRow")).size(), 2);

        // Switch period to Last 7 days via the period selector.
        QQuickItem *periodBox = itemNamed(page, QStringLiteral("statsPeriodBox"));
        QVERIFY(periodBox);
        periodBox->setProperty("currentIndex", 1);
        QVERIFY(QMetaObject::invokeMethod(periodBox, "activated", Q_ARG(int, 1)));
#if ARAEPLAY_UI_RUST
        QTRY_COMPARE(prop<int>(fixture.listeningStatsObject(), "period"), static_cast<int>(ListeningStatsEnums::Last7Days));
#else
        QTRY_COMPARE(prop<int>(fixture.listeningStatsObject(), "period"), static_cast<int>(ListeningStats::Last7Days));
#endif
        QTRY_COMPARE(totalPlaysLabel->property("text").toString(), QStringLiteral("2"));
        QCOMPARE(itemsNamed(page, QStringLiteral("dailyBarItem")).size(), 7);

        // Switch back to All time.
        periodBox->setProperty("currentIndex", 0);
        QVERIFY(QMetaObject::invokeMethod(periodBox, "activated", Q_ARG(int, 0)));
        QTRY_COMPARE(totalPlaysLabel->property("text").toString(), QStringLiteral("3"));

        // Play action on the first top song starts playback.
        QQuickItem *playButton = itemNamed(page, QStringLiteral("topSongPlayButton"));
        QVERIFY(playButton);
        click(fixture.window, playButton);
        QTRY_COMPARE_WITH_TIMEOUT(prop<Song>(fixture.controllerObject(), "currentSong").id, QStringLiteral("s0-0-0"), 15'000);

        // Clicking a top artist link navigates to the artist albums page.
        QQuickItem *artistLink = itemNamed(page, QStringLiteral("topArtistLink"));
        QVERIFY(artistLink);
        click(fixture.window, artistLink);
        QTRY_COMPARE(fixture.window->property("pageStack").value<QObject *>()->property("depth").toInt(), 2);

        // Go back to StatsPage and verify clearing history restores empty placeholder.
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("StatsPage"))));
        page = currentPage(fixture.window);
        QVERIFY(page);
#if ARAEPLAY_UI_RUST
        Rust::PlayHistoryCoreModel history;
        history.setSession(&fixture.session);
#else
        PlayHistoryModel history;
        history.setSession(&fixture.cppOnlySession()); // The history model takes the C++ session.
#endif
        QTRY_COMPARE(history.getCount(), 3);
        history.clear();
        QTRY_VERIFY(itemNamed(page, QStringLiteral("statsPlaceholder")) != nullptr);
    }

    void narrowWindowWrapsCardsWithoutOverflow()
    {
        UiFixture fixture(configFile("narrow"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());

        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        const Song s1 = songOf(QStringLiteral("s0-0-0"), QStringLiteral("Very Long Song Name For Narrow Layout Verification"), QStringLiteral("ar0"), QStringLiteral("Very Long Artist Name For Narrow Layout"), QStringLiteral("al0-0"), QStringLiteral("Very Long Album Name For Narrow Layout"), 150'000);
        cppOnlyAddPlays(fixture, {{s1, now}});

        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("StatsPage"))));
        fixture.window->resize(fixture.window->minimumWidth(), 700);
        QTest::qWait(500);

        QQuickItem *page = currentPage(fixture.window);
        QVERIFY(page);
        QQuickItem *flow = nullptr;
        QTRY_VERIFY((flow = itemNamed(page, QStringLiteral("statsSummaryFlow"))) != nullptr);
        QVERIFY(flow->property("columns").toInt() <= 2);
        const QRectF flowRect = flow->mapRectToScene(QRectF(0, 0, flow->width(), flow->height()));
        QVERIFY(flowRect.right() <= fixture.window->width() + 1);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiStats test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uistats.moc"
