// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the colours from the cover art. The tests use the real QML of the application with the fake server, on the offscreen platform.
// A test reads the colours of the surfaces from the image of the window, and the colours of each colour set of Kirigami from probe items.
// No test uses a real server.
#include "uifixture.h"

#if !ARAEPLAY_UI_RUST
#include "core/theme/hct.h"
#else
#include "araeplay_desktop/src/testing.cxx.h"
#endif

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QBuffer>
#include <QDir>
#include <QElapsedTimer>
#include <QIcon>
#include <QImage>
#include <QQmlComponent>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <cmath>

using namespace Araeplay;
#if ARAEPLAY_UI_RUST
using TestDynamicColors = Testing::DynamicColors;
#else
using TestDynamicColors = Araeplay::DynamicColors;
#endif
using Contrast = TestDynamicColors::Contrast;

namespace
{
QByteArray pngOf(const QColor &colour)
{
    QImage image(64, 64, QImage::Format_ARGB32);
    image.fill(colour);
    QByteArray bytes;
    QBuffer buffer(&bytes);
    buffer.open(QIODevice::WriteOnly);
    image.save(&buffer, "PNG");
    return bytes;
}

bool near(const QColor &first, const QColor &second, int tolerance = 2)
{
    return std::abs(first.red() - second.red()) <= tolerance && std::abs(first.green() - second.green()) <= tolerance
        && std::abs(first.blue() - second.blue()) <= tolerance;
}

/// The colours that Kirigami gives for one colour set.
struct SetColours {
    QColor background, alternate, text, disabledText, link, visited, negative, neutral, positive, highlight, highlightedText, focus, hover;
};

const char *kProbeSource = R"(
import QtQuick
import org.kde.kirigami as Kirigami
Item {
    property int set: 0
    Kirigami.Theme.colorSet: set
    Kirigami.Theme.inherit: false
    readonly property color background: Kirigami.Theme.backgroundColor
    readonly property color alternate: Kirigami.Theme.alternateBackgroundColor
    readonly property color text: Kirigami.Theme.textColor
    readonly property color disabledText: Kirigami.Theme.disabledTextColor
    readonly property color link: Kirigami.Theme.linkColor
    readonly property color visited: Kirigami.Theme.visitedLinkColor
    readonly property color negative: Kirigami.Theme.negativeTextColor
    readonly property color neutral: Kirigami.Theme.neutralTextColor
    readonly property color positive: Kirigami.Theme.positiveTextColor
    readonly property color highlight: Kirigami.Theme.highlightColor
    readonly property color highlightedText: Kirigami.Theme.highlightedTextColor
    readonly property color focusMark: Kirigami.Theme.focusColor
    readonly property color hoverMark: Kirigami.Theme.hoverColor
}
)";

/// The sets of Kirigami.Theme in the order of the enumeration: View, Window, Button, Selection, Tooltip, Complementary, Header.
constexpr int kSetCount = 7;
} // namespace

class TestUiDynamicTheme : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    static QList<QQuickItem *> itemsBelow(QQuickItem *root)
    {
        QList<QQuickItem *> items;
        for (QQuickItem *child : root->childItems()) {
            items.append(child);
            items.append(itemsBelow(child));
        }
        return items;
    }

    static QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
    {
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->objectName() == name && item->isVisible()) {
                return item;
            }
        }
        return nullptr;
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint());
    }

    static QColor pixelAt(const QImage &image, const QPointF &point)
    {
        return image.pixelColor(std::clamp(static_cast<int>(point.x()), 0, image.width() - 1), std::clamp(static_cast<int>(point.y()), 0, image.height() - 1));
    }

    /// The number of pixels in a rectangle of the image that are near a colour.
    static int countNear(const QImage &image, const QRect &area, const QColor &colour)
    {
        int count = 0;
        for (int y = std::max(0, area.top()); y < std::min(image.height(), area.bottom()); ++y) {
            for (int x = std::max(0, area.left()); x < std::min(image.width(), area.right()); ++x) {
                count += near(image.pixelColor(x, y), colour, 6) ? 1 : 0;
            }
        }
        return count;
    }

    /// The number of pixels in a rectangle of the image that have the hue of a colour (inside 15 degrees) and a clear chroma. The style of the
    /// desktop draws a slider with a mix of the accent colour, so the exact colour is not the colour of the scheme.
    static int countHue(const QImage &image, const QRect &area, const QColor &colour)
    {
#if ARAEPLAY_UI_RUST
        const double hue = Testing::theme_hct_hue(colour.rgb());
        int count = 0;
        for (int y = std::max(0, area.top()); y < std::min(image.height(), area.bottom()); ++y) {
            for (int x = std::max(0, area.left()); x < std::min(image.width(), area.right()); ++x) {
                const QRgb rgb = image.pixelColor(x, y).rgb();
                const double pixelHue = Testing::theme_hct_hue(rgb);
                const double pixelChroma = Testing::theme_hct_chroma(rgb);
                const double difference = std::abs(std::fmod(pixelHue - hue + 540.0, 360.0) - 180.0);
                count += (pixelChroma > 12.0 && difference < 15.0) ? 1 : 0;
            }
        }
        return count;
#else
        const double hue = ColorScience::hctFromRgb(colour.rgb()).hue;
        int count = 0;
        for (int y = std::max(0, area.top()); y < std::min(image.height(), area.bottom()); ++y) {
            for (int x = std::max(0, area.left()); x < std::min(image.width(), area.right()); ++x) {
                const Hct pixel = ColorScience::hctFromRgb(image.pixelColor(x, y).rgb());
                const double difference = std::abs(std::fmod(pixel.hue - hue + 540.0, 360.0) - 180.0);
                count += (pixel.chroma > 12.0 && difference < 15.0) ? 1 : 0;
            }
        }
        return count;
#endif
    }

    struct Run {
        explicit Run(const QString &file)
            : fixture(file)
        {
        }

        UiFixture fixture;
        QList<QQuickItem *> probes;
        /// The colour scheme file of the system, if the platform names one. The application gives it back when the option is off.
        QVariant systemSchemePath;

        /// The fake server gives each album its own cover (a red one, a blue one, and a grey one), and the songs of an album share it.
        bool start()
        {
            fixture.server.songsShareAlbumCover = true;
            fixture.server.coverImages.insert(QStringLiteral("al-al0-0"), pngOf(QColor(200, 50, 40)));
            fixture.server.coverImages.insert(QStringLiteral("al-al0-1"), pngOf(QColor(40, 90, 200)));
            fixture.server.coverImages.insert(QStringLiteral("al-al0-2"), pngOf(QColor(128, 128, 128)));
            if (!fixture.load()) {
                return false;
            }
            fixture.window->resize(1200, 800);
            if (!fixture.connectToServer() || !fixture.activate()) {
                return false;
            }
            // The test reads the sort bar of the albums page. The start page is the Home page, which has none.
            if (!QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage")))) {
                return false;
            }
            systemSchemePath = qApp->property("KDE_COLOR_SCHEME_PATH");
            QQmlComponent component(&fixture.engine);
            component.setData(kProbeSource, QUrl());
            for (int set = 0; set < kSetCount; ++set) {
                auto *probe = qobject_cast<QQuickItem *>(component.createWithInitialProperties({{QStringLiteral("set"), set}}));
                if (!probe) {
                    return false;
                }
                probe->setParentItem(fixture.window->contentItem());
                probes.append(probe);
            }
            return true;
        }

        void playAlbum(const QString &albumId, int row = 0)
        {
            Testing::invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), albumId}}, row);
        }

        SetColours colours(int set) const
        {
            const auto get = [this, set](const char *name) {
                return probes.at(set)->property(name).value<QColor>();
            };
            return {get("background"), get("alternate"), get("text"), get("disabledText"), get("link"), get("visited"),
                    get("negative"), get("neutral"), get("positive"), get("highlight"), get("highlightedText"), get("focusMark"), get("hoverMark")};
        }

        /// The image of the main window. With ARAEPLAY_SHOT_DIR set, the test also saves it as "<name>.png".
        QImage grab(const QString &name = QString()) const
        {
            QTest::qWait(50);
            const QImage image = fixture.window->grabWindow();
            const QString directory = qEnvironmentVariable("ARAEPLAY_SHOT_DIR");
            if (!directory.isEmpty() && !name.isEmpty()) {
                image.save(QDir(directory).filePath(name + QStringLiteral(".png")));
            }
            return image;
        }
    };

    /// The points of the main window that show one surface of each kind. A point is where no text or icon is.
    struct Surfaces {
        QPointF header;
        QPointF sortBar;
        QPointF content;
        QRect sidebar;
        QRect volumeSlider;
    };

    static Surfaces surfacesOf(QQuickWindow *window)
    {
        Surfaces surfaces;
        QQuickItem *back = itemNamed(window, QStringLiteral("backButton"));
        QQuickItem *sortBar = itemNamed(window, QStringLiteral("sortBar"));
        QQuickItem *volume = itemNamed(window, QStringLiteral("volumeSlider"));
        if (!back || !sortBar || !volume) {
            return surfaces;
        }
        surfaces.header = QPointF(3, back->mapToScene(QPointF(0, back->height() / 2)).y());
        surfaces.sortBar = sortBar->mapToScene(QPointF(3, sortBar->height() / 2));
        surfaces.content = QPointF(window->width() - 8, sortBar->mapToScene(QPointF(0, 0)).y() + sortBar->height() + 20);
        surfaces.sidebar = QRect(0, 60, 260, 300);
        surfaces.volumeSlider = volume->mapRectToScene(QRectF(0, 0, volume->width(), volume->height())).toAlignedRect();
        return surfaces;
    }

    /// One scheme colour that is a background or an alternate background of some colour set.
    static bool isSchemeBackground(const QColor &colour, const TestDynamicColors::Scheme &scheme)
    {
        for (const TestDynamicColors::ColorSet *set : {&scheme.window, &scheme.view, &scheme.button, &scheme.header, &scheme.tooltip}) {
            if (near(colour, QColor::fromRgb(set->background)) || near(colour, QColor::fromRgb(set->alternateBackground))) {
                return true;
            }
        }
        return false;
    }

    static double ratio(const QColor &first, const QColor &second)
    {
#if ARAEPLAY_UI_RUST
        return Testing::theme_contrast_ratio(first.rgb(), second.rgb());
#else
        return ColorScience::contrastRatio(first.rgb(), second.rgb());
#endif
    }

    /// The first problem in the colours that Kirigami gives for each colour set: a colour that is not the one of the scheme, or a pair
    /// of text and background that is below its limit. Empty when there is no problem.
    static QString probeProblem(const Run &run, const TestDynamicColors::Scheme &scheme)
    {
        const TestDynamicColors::ColorSet *expected[kSetCount] = {&scheme.view, &scheme.window, &scheme.button, &scheme.selection, &scheme.tooltip, &scheme.tooltip, &scheme.header};
        for (int set = 0; set < kSetCount; ++set) {
            const SetColours c = run.colours(set);
            const TestDynamicColors::ColorSet &e = *expected[set];
            const QString where = QStringLiteral("set %1: ").arg(set);
            if (!near(c.background, QColor::fromRgb(e.background)) || !near(c.alternate, QColor::fromRgb(e.alternateBackground))) {
                return where + QStringLiteral("the backgrounds are ") + c.background.name() + QLatin1Char(' ') + c.alternate.name();
            }
            if (!near(c.text, QColor::fromRgb(e.text)) || !near(c.link, QColor::fromRgb(e.link)) || !near(c.negative, QColor::fromRgb(e.negativeText))) {
                return where + QStringLiteral("a text colour is not the colour of the scheme");
            }
            for (const QColor &background : {c.background, c.alternate}) {
                const std::pair<const char *, std::pair<QColor, double>> pairs[] = {
                    {"text", {c.text, Contrast::kText}},
                    {"link", {c.link, Contrast::kText}},
                    {"visited link", {c.visited, Contrast::kText}},
                    {"negative text", {c.negative, Contrast::kText}},
                    {"neutral text", {c.neutral, Contrast::kText}},
                    {"positive text", {c.positive, Contrast::kText}},
                    {"disabled text", {c.disabledText, Contrast::kLargeOrControl}},
                    {"focus mark", {c.focus, Contrast::kLargeOrControl}},
                    {"hover mark", {c.hover, Contrast::kLargeOrControl}},
                };
                for (const auto &[name, check] : pairs) {
                    if (ratio(check.first, background) < check.second) {
                        return where + QLatin1String(name) + QStringLiteral(" on ") + background.name() + QStringLiteral(": ") + QString::number(ratio(check.first, background));
                    }
                }
            }
            if (ratio(c.highlightedText, c.highlight) < Contrast::kText) {
                return where + QStringLiteral("the text on the selection is below the limit");
            }
        }
        // The accent fill (slider, selected row) stands out from the surfaces of the window.
        const SetColours window = run.colours(1);
        const SetColours view = run.colours(0);
        for (const QColor &background : {window.background, window.alternate, view.background, view.alternate}) {
            if (ratio(window.highlight, background) < Contrast::kLargeOrControl) {
                return QStringLiteral("the accent fill is too close to ") + background.name();
            }
        }
        return QString();
    }

    /// The colours of the surfaces now.
    struct Snapshot {
        QColor header, sortBar, content;
        int sidebarAccent = 0;
        int sliderAccent = 0;
        QColor popup, mini, settings;
    };

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void theOptionIsOffByDefaultAndTheColoursAreTheSystemColours()
    {
        Run run(m_config.filePath(QStringLiteral("off")));
        QVERIFY(run.start());
        run.playAlbum(QStringLiteral("al0-0"));
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.controllerObject(), "hasSong"));
        QTest::qWait(300);
        QVERIFY(!Testing::prop<bool>(run.fixture.settingsObject(), "dynamicTheme"));
        QVERIFY(!Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QCOMPARE(run.fixture.cppOnlyDynamicTheme().calculations(), 0);
        QCOMPARE(qApp->property("KDE_COLOR_SCHEME_PATH"), run.systemSchemePath);
        // The server got no request for a cover from the theme.
        const int requests = run.fixture.server.hits(QStringLiteral("/rest/getCoverArt"));
        QTest::qWait(300);
        QCOMPARE(run.fixture.server.hits(QStringLiteral("/rest/getCoverArt")), requests);
    }

    void everySurfaceFollowsTheCoverInTheLightAndTheDarkScheme()
    {
        Run run(m_config.filePath(QStringLiteral("on")));
        QVERIFY(run.start());
        run.playAlbum(QStringLiteral("al0-0"));
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.controllerObject(), "hasSong"));
        QTest::qWait(300);

        // Open the extra windows and the popup, so that the images show them. The colours of the system are the base.
        QVERIFY(QMetaObject::invokeMethod(run.fixture.window, "toggleMiniPlayer"));
        auto *mini = run.fixture.window->findChild<QQuickWindow *>(QStringLiteral("miniPlayerWindow"));
        QVERIFY(mini);
        QTRY_VERIFY(mini->isVisible());
        QVERIFY(QMetaObject::invokeMethod(run.fixture.window, "openSettings", Q_ARG(QString, QStringLiteral("general"))));
        auto *settings = run.fixture.window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
        QVERIFY(settings);
        QTRY_VERIFY(settings->isVisible());
        QQuickItem *speed = itemNamed(run.fixture.window, QStringLiteral("speedButton"));
        QVERIFY(speed);
        click(run.fixture.window, speed);
        QTRY_VERIFY(itemNamed(run.fixture.window, QStringLiteral("speedSlider")));
        QObject *popup = run.fixture.window->findChild<QObject *>(QStringLiteral("speedPopup"));
        QVERIFY(popup);
        auto *popupContent = popup->property("contentItem").value<QQuickItem *>();
        QVERIFY(popupContent);

        const Surfaces surfaces = surfacesOf(run.fixture.window);
        QVERIFY(!surfaces.volumeSlider.isEmpty());
        const auto snapshot = [&]() {
            Snapshot s;
            const QImage main = run.grab();
            s.header = pixelAt(main, surfaces.header);
            s.sortBar = pixelAt(main, surfaces.sortBar);
            s.content = pixelAt(main, surfaces.content);
            s.popup = pixelAt(main, popupContent->mapToScene(QPointF(2, 2)));
            s.mini = pixelAt(mini->grabWindow(), QPointF(mini->width() - 3, 3));
            s.settings = pixelAt(settings->grabWindow(), QPointF(settings->width() - 8, settings->height() / 2));
            return s;
        };
        const Snapshot system = snapshot();
        const SetColours systemWindow = run.colours(1);

        QElapsedTimer timer;
        timer.start();
        Testing::setProp(run.fixture.settingsObject(), "dynamicTheme", true);
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        run.grab();
        qInfo() << "The switch of the colours and the first frame took" << timer.elapsed() << "ms";
        QCOMPARE(run.fixture.cppOnlyDynamicTheme().calculations(), 1);

        for (bool dark : {true, false}) {
            run.fixture.cppOnlyDynamicTheme().setSchemeOverride(dark);
            QTest::qWait(100);
            const TestDynamicColors::Scheme scheme = run.fixture.cppOnlyDynamicScheme();
            const QString problem = probeProblem(run, scheme);
            QVERIFY2(problem.isEmpty(), qPrintable(problem));

            const Snapshot on = snapshot();
            const QString mode = dark ? QStringLiteral("dark: ") : QStringLiteral("light: ");
            // Each surface has changed, and it shows a colour of the scheme.
            const std::pair<const char *, std::pair<QColor, QColor>> surfacesToCheck[] = {
                {"header", {system.header, on.header}},
                {"sort bar", {system.sortBar, on.sortBar}},
                {"content", {system.content, on.content}},
                {"popup", {system.popup, on.popup}},
                {"mini player", {system.mini, on.mini}},
                {"settings window", {system.settings, on.settings}},
            };
            for (const auto &[name, colours] : surfacesToCheck) {
                QVERIFY2(!near(colours.first, colours.second, 4), qPrintable(mode + QLatin1String(name) + QStringLiteral(" did not change: ") + colours.second.name()));
                QVERIFY2(isSchemeBackground(colours.second, scheme), qPrintable(mode + QLatin1String(name) + QStringLiteral(" is not a scheme colour: ") + colours.second.name()));
            }
            // The accent fills the volume slider and the selected item of the sidebar.
            const QImage image = run.grab(dark ? QStringLiteral("dynamic-dark") : QStringLiteral("dynamic-light"));
            const QColor accent = QColor::fromRgb(scheme.selection.background);
            QVERIFY2(countHue(image, surfaces.volumeSlider, accent) > 20, qPrintable(mode + QStringLiteral("the slider has no accent")));
            QVERIFY2(countNear(image, surfaces.sidebar, accent) > 200, qPrintable(mode + QStringLiteral("the sidebar has no accent")));
            QVERIFY(countNear(image, surfaces.sidebar, QColor::fromRgb(systemWindow.highlight.rgb())) < 50 || near(systemWindow.highlight, accent));
        }
        QVERIFY(QMetaObject::invokeMethod(run.fixture.window, "toggleMiniPlayer"));
    }

    void switchingTheOptionOffGivesBackTheSystemColoursExactly()
    {
        Run run(m_config.filePath(QStringLiteral("restore")));
        QVERIFY(run.start());
        run.playAlbum(QStringLiteral("al0-0"));
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.controllerObject(), "hasSong"));
        QTest::qWait(300);
        const Surfaces surfaces = surfacesOf(run.fixture.window);
        const QImage before = run.grab(QStringLiteral("system"));
        const SetColours viewBefore = run.colours(0);
        const SetColours headerBefore = run.colours(6);
        const QPalette paletteBefore = QApplication::palette();

        Testing::setProp(run.fixture.settingsObject(), "dynamicTheme", true);
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QTRY_VERIFY(!near(pixelAt(run.grab(), surfaces.header), pixelAt(before, surfaces.header), 4));

        Testing::setProp(run.fixture.settingsObject(), "dynamicTheme", false);
        QTRY_VERIFY(!Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QCOMPARE(qApp->property("KDE_COLOR_SCHEME_PATH"), run.systemSchemePath);
        QTest::qWait(200);
        const QImage after = run.grab();
        for (const QPointF &point : {surfaces.header, surfaces.sortBar, surfaces.content}) {
            QCOMPARE(pixelAt(after, point), pixelAt(before, point));
        }
        QCOMPARE(run.colours(0).background, viewBefore.background);
        QCOMPARE(run.colours(0).text, viewBefore.text);
        QCOMPARE(run.colours(6).background, headerBefore.background);
        QCOMPARE(run.colours(6).disabledText, headerBefore.disabledText);
        QCOMPARE(QApplication::palette(), paletteBefore);
    }

    void aSongOfTheSameAlbumDoesNotCalculateAgain()
    {
        Run run(m_config.filePath(QStringLiteral("same")));
        QVERIFY(run.start());
        Testing::setProp(run.fixture.settingsObject(), "dynamicTheme", true);
        run.playAlbum(QStringLiteral("al0-0"), 0);
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QCOMPARE(run.fixture.cppOnlyDynamicTheme().calculations(), 1);
        const int requests = run.fixture.server.hits(QStringLiteral("/rest/getCoverArt"));
        const TestDynamicColors::Scheme first = run.fixture.cppOnlyDynamicScheme();

        run.playAlbum(QStringLiteral("al0-0"), 2);
        QTRY_COMPARE(Testing::prop<QVariant>(run.fixture.controllerObject(), "currentSong").value<Song>().id, Testing::invokeR<QVariant>(run.fixture.queueObject(), "item", 2).value<Song>().id);
        QTest::qWait(300);
        QCOMPARE(run.fixture.cppOnlyDynamicTheme().calculations(), 1);
        QVERIFY(run.fixture.cppOnlyDynamicScheme() == first);

        // Another album has another cover: one more calculation, other colours.
        run.playAlbum(QStringLiteral("al0-1"), 0);
        QTRY_COMPARE(run.fixture.cppOnlyDynamicTheme().calculations(), 2);
        QTRY_VERIFY(!(run.fixture.cppOnlyDynamicScheme() == first));
        QVERIFY(run.fixture.server.hits(QStringLiteral("/rest/getCoverArt")) > requests);

        // The first album again: the palette comes from the memory.
        const int calculations = run.fixture.cppOnlyDynamicTheme().calculations();
        const int coverRequests = run.fixture.server.hits(QStringLiteral("/rest/getCoverArt"));
        run.playAlbum(QStringLiteral("al0-0"), 0);
        QTRY_VERIFY(run.fixture.cppOnlyDynamicScheme() == first);
        QCOMPARE(run.fixture.cppOnlyDynamicTheme().calculations(), calculations);
        QCOMPARE(run.fixture.server.hits(QStringLiteral("/rest/getCoverArt")), coverRequests);
    }

    void noCoverAndNoColourGiveTheSystemColours()
    {
        Run run(m_config.filePath(QStringLiteral("none")));
        QVERIFY(run.start());
        const SetColours systemView = run.colours(0);
        Testing::setProp(run.fixture.settingsObject(), "dynamicTheme", true);
        // No song: nothing to follow.
        QVERIFY(!Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));

        run.playAlbum(QStringLiteral("al0-0"));
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QVERIFY(run.colours(0).background != systemView.background);

        // A grey cover has no clear colour.
        run.playAlbum(QStringLiteral("al0-2"));
        QTRY_VERIFY(!Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QCOMPARE(run.colours(0).background, systemView.background);

        run.playAlbum(QStringLiteral("al0-0"));
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));

        // The queue is empty: no song.
        Testing::invoke(run.fixture.queueObject(), "clear");
        QTRY_VERIFY(!Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QCOMPARE(run.colours(0).background, systemView.background);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiDynamicTheme test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uidynamictheme.moc"
