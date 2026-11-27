// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the artist info on the page of an artist. The tests use the real QML of the application with the fake server, on the offscreen
// platform. A test acts as the user does: clicks on the toggle of the biography and on a tile of a similar artist. No test uses a real server.
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Flutterplay;
using Testing::child;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::propOr;
using Testing::setProp;
using Testing::waitForProp;

class TestUiArtistInfo : public QObject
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
        for (QQuickItem *child : root->childItems()) {
            items.append(child);
            items.append(itemsBelow(child));
        }
        return items;
    }

    static QQuickItem *itemNamed(QQuickItem *root, const QString &name)
    {
        if (!root) {
            return nullptr;
        }
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    static QObject *pageStack(QQuickWindow *window)
    {
        return window->property("pageStack").value<QObject *>();
    }

    static QQuickItem *currentPage(QQuickWindow *window)
    {
        return qobject_cast<QQuickItem *>(pageStack(window)->property("currentItem").value<QObject *>());
    }

    static bool shows(QQuickItem *item)
    {
        return item && item->isVisible() && item->width() > 0 && item->height() > 0;
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    /// Open the page of an artist.
    static bool openArtist(QQuickWindow *window, const QString &artistId)
    {
        return QMetaObject::invokeMethod(window, "openArtist", Q_ARG(QString, artistId), Q_ARG(QString, QStringLiteral("Artist ") + artistId));
    }

    static int infoCalls(const UiFixture &fixture)
    {
        return fixture.server.hits(QStringLiteral("/rest/getArtistInfo2"));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void theOptionIsOffAtFirstSoThePageShowsNothingAndAsksNothing()
    {
        UiFixture fixture(configFile("off"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        QVERIFY(fixture.connectToServer());
        QVERIFY(!prop<bool>(fixture.settingsObject(), "artistInfo"));
        QVERIFY(openArtist(fixture.window, QStringLiteral("ar1")));
        QTRY_COMPARE(pageStack(fixture.window)->property("depth").toInt(), 2);
        // The images are a separate option: turning them on does not turn the info on.
        setProp(fixture.settingsObject(), "artistImages", true);
        QTest::qWait(500);
        QCOMPARE(infoCalls(fixture), 0);
        QVERIFY(!shows(itemNamed(currentPage(fixture.window), QStringLiteral("artistInfoSection"))));
    }

    void theBiographyIsCutToFewLinesAndTheToggleShowsAllOfIt()
    {
        UiFixture fixture(configFile("biography"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        setProp(fixture.settingsObject(), "artistInfo", true);
        QVERIFY(fixture.connectToServer());
        QVERIFY(openArtist(fixture.window, QStringLiteral("ar1")));
        QQuickItem *section = nullptr;
        QTRY_VERIFY(shows(section = itemNamed(currentPage(fixture.window), QStringLiteral("artistInfoSection"))));
        QCOMPARE(infoCalls(fixture), 1);

        QQuickItem *biography = itemNamed(section, QStringLiteral("artistBiography"));
        QVERIFY(biography);
        // The text is plain: no tag, and the link text stays. The label does not read it as rich text.
        const QString text = biography->property("text").toString();
        QVERIFY(text.startsWith(QLatin1String("Artist 0001 is a band")));
        QVERIFY(text.endsWith(QLatin1String("Read more on Last.fm")));
        QVERIFY(!text.contains(QLatin1Char('<')));
        QCOMPARE(biography->property("textFormat").toInt(), int(Qt::PlainText));
        // Four lines at most, and the toggle is there.
        QCOMPARE(biography->property("maximumLineCount").toInt(), 4);
        QTRY_VERIFY(biography->property("truncated").toBool());
        QQuickItem *toggle = itemNamed(section, QStringLiteral("artistBiographyToggle"));
        QVERIFY(toggle);
        QTRY_VERIFY(shows(toggle));
        QCOMPARE(toggle->property("text").toString(), QStringLiteral("Show more"));
        const qreal collapsed = biography->height();
        // With FLUTTERPLAY_SHOT_DIR set, the test saves an image of the page.
        const QString directory = qEnvironmentVariable("FLUTTERPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QTest::qWait(500);
            QVERIFY(fixture.window->grabWindow().save(QDir(directory).filePath(QStringLiteral("ArtistInfo.png"))));
        }

        click(fixture.window, toggle);
        QTRY_COMPARE(toggle->property("text").toString(), QStringLiteral("Show less"));
        QTRY_VERIFY(!biography->property("truncated").toBool());
        QTRY_VERIFY(biography->height() > collapsed + 1);
        QVERIFY(shows(toggle));

        click(fixture.window, toggle);
        QTRY_COMPARE(toggle->property("text").toString(), QStringLiteral("Show more"));
        QTRY_COMPARE(biography->height(), collapsed);
    }

    void theLinksAreThereAndAreAddresses()
    {
        UiFixture fixture(configFile("links"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        setProp(fixture.settingsObject(), "artistInfo", true);
        QVERIFY(fixture.connectToServer());
        QVERIFY(openArtist(fixture.window, QStringLiteral("ar2")));
        QQuickItem *section = nullptr;
        QTRY_VERIFY(shows(section = itemNamed(currentPage(fixture.window), QStringLiteral("artistInfoSection"))));
        QQuickItem *lastFm = itemNamed(section, QStringLiteral("artistLastFmLink"));
        QQuickItem *musicBrainz = itemNamed(section, QStringLiteral("artistMusicBrainzLink"));
        QTRY_VERIFY(shows(lastFm));
        QVERIFY(shows(musicBrainz));
        auto *source = section->property("source").value<QObject *>();
        QVERIFY(source);
        QVERIFY(source->property("lastFmUrl").toString().startsWith(QLatin1String("https://www.last.fm/")));
        QCOMPARE(source->property("musicBrainzUrl").toString(), QStringLiteral("https://musicbrainz.org/artist/00000000-0000-4000-8000-000000000002"));
    }

    void aSimilarArtistOpensItsPage()
    {
        UiFixture fixture(configFile("similar"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        setProp(fixture.settingsObject(), "artistInfo", true);
        QVERIFY(fixture.connectToServer());
        QVERIFY(openArtist(fixture.window, QStringLiteral("ar1")));
        QQuickItem *list = nullptr;
        QTRY_VERIFY(shows(list = itemNamed(currentPage(fixture.window), QStringLiteral("similarArtistsList"))));
        QQuickItem *tile = nullptr;
        QTRY_VERIFY(shows(tile = itemNamed(list, QStringLiteral("artistTile"))));
        QCOMPARE(tile->property("artistId").toString(), QStringLiteral("ar2"));
        QCOMPARE(tile->property("artistName").toString(), QStringLiteral("Artist 0002"));
        const int depth = pageStack(fixture.window)->property("depth").toInt();
        click(fixture.window, tile);
        QTRY_COMPARE(pageStack(fixture.window)->property("depth").toInt(), depth + 1);
        QCOMPARE(currentPage(fixture.window)->property("artistId").toString(), QStringLiteral("ar2"));
        // The section of the new page shows the info of that artist.
        QQuickItem *section = nullptr;
        QTRY_VERIFY(shows(section = itemNamed(currentPage(fixture.window), QStringLiteral("artistInfoSection"))));
        QTRY_COMPARE(itemNamed(section, QStringLiteral("artistBiography"))->property("text").toString().left(11), QStringLiteral("Artist 0002"));
    }

    void anArtistWithoutInfoShowsNoSection()
    {
        UiFixture fixture(configFile("empty"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        fixture.server.artistInfoAvailable = false;
        setProp(fixture.settingsObject(), "artistInfo", true);
        QVERIFY(fixture.connectToServer());
        QVERIFY(openArtist(fixture.window, QStringLiteral("ar1")));
        QTRY_COMPARE(infoCalls(fixture), 1);
        QTest::qWait(300);
        QVERIFY(!shows(itemNamed(currentPage(fixture.window), QStringLiteral("artistInfoSection"))));
    }

    void turningTheOptionOffHidesTheSection()
    {
        UiFixture fixture(configFile("switch"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        setProp(fixture.settingsObject(), "artistInfo", true);
        QVERIFY(fixture.connectToServer());
        QVERIFY(openArtist(fixture.window, QStringLiteral("ar1")));
        QQuickItem *section = nullptr;
        QTRY_VERIFY(shows(section = itemNamed(currentPage(fixture.window), QStringLiteral("artistInfoSection"))));
        setProp(fixture.settingsObject(), "artistInfo", false);
        QTRY_VERIFY(!shows(section));
        QCOMPARE(infoCalls(fixture), 1);
    }

    void offlineModeShowsTheCachedBiographyAndAsksNothing()
    {
        UiFixture fixture(configFile("offline"));
        QVERIFY(fixture.load());
        fixture.window->resize(1400, 900);
        setProp(fixture.settingsObject(), "artistInfo", true);
        QVERIFY(fixture.connectToServer());
        QVERIFY(openArtist(fixture.window, QStringLiteral("ar1")));
        QQuickItem *section = nullptr;
        QTRY_VERIFY(shows(section = itemNamed(currentPage(fixture.window), QStringLiteral("artistInfoSection"))));
        QTRY_VERIFY(shows(itemNamed(section, QStringLiteral("similarArtistsList"))));
        QCOMPARE(infoCalls(fixture), 1);

        // Offline: the biography stays, no album is ready, so no similar artist is there.
        QVERIFY(invokeR<bool>(child(fixture.sessionObject(), "offlineMode"), "setManualOffline", true));
        QTRY_VERIFY(!shows(itemNamed(section, QStringLiteral("similarArtistsList"))));
        QVERIFY(shows(section));
        QVERIFY(shows(itemNamed(section, QStringLiteral("artistBiography"))));

        // The page of an artist that was never asked about shows nothing and sends no request.
        QVERIFY(openArtist(fixture.window, QStringLiteral("ar3")));
        QTest::qWait(400);
        QVERIFY(!shows(itemNamed(currentPage(fixture.window), QStringLiteral("artistInfoSection"))));
        QCOMPARE(infoCalls(fixture), 1);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiArtistInfo test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uiartistinfo.moc"
