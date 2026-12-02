// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the strip of the visualiser in the bar and of its settings page. The tests use the real QML of the application with the fake server,
// // on the offscreen platform. A test acts as the user does: clicks on the strip and presses keys. No test uses a real server.
#include "uifixture.h"

#include "flutterplay_desktop/src/testing.cxx.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QBuffer>
#include <QDir>
#include <QIcon>
#include <QImage>
#include <QList>
#include <QQmlExpression>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <cmath>

using namespace Flutterplay;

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

void click(QQuickWindow *window, QQuickItem *item)
{
    QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint());
}

/// The geometry of the items of the bar. The strip must not change any of them.
struct BarGeometry {
    QRectF text, buttons, favorite, seek, speed, volume;
    friend bool operator==(const BarGeometry &, const BarGeometry &) = default;
};

QRectF sceneRect(QQuickWindow *window, const QString &name)
{
    QQuickItem *item = itemNamed(window, name);
    return item ? QRectF(item->mapToScene(QPointF(0, 0)), QSizeF(item->width(), item->height())) : QRectF();
}

BarGeometry barGeometry(QQuickWindow *window)
{
    return {sceneRect(window, QStringLiteral("barTextBox")),
            sceneRect(window, QStringLiteral("barButtons")),
            sceneRect(window, QStringLiteral("barFavoriteButton")),
            sceneRect(window, QStringLiteral("barSeekBar")),
            sceneRect(window, QStringLiteral("barSpeed")),
            sceneRect(window, QStringLiteral("volumeSlider"))};
}

// The Rust objects. The drawing item is the Rust item, and the colour mode is the enum of the Rust class.
using Drawing = Rust::VisualiserItem;
constexpr int kCustomColourMode = static_cast<int>(Rust::VisualiserController::VisualiserControllerColourMode::CustomColour);

/// A frame with one loud band. The other bands have no sound (-120 dB).
Rust::LevelFrame loudFrame()
{
    Rust::LevelFrame frame{};
    frame.band_db.fill(-120.0F);
    frame.band_db[10] = -20.0F;
    frame.minimum = -0.5F;
    frame.maximum = 0.5F;
    return frame;
}

/// The vertices of the triangles of the picture, as points. The Rust item gives x and y in one flat list.
QList<QPointF> trianglePointsOf(Drawing *drawing)
{
    const QList<float> flat = drawing->trianglePoints();
    QList<QPointF> points;
    for (qsizetype i = 0; i + 1 < flat.size(); i += 2) {
        points.append(QPointF(flat.at(i), flat.at(i + 1)));
    }
    return points;
}

} // namespace

class TestUiVisualiser : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    struct Run {
        explicit Run(const QString &file)
            : fixture(file)
        {
        }

        UiFixture fixture;

        bool start(bool covers = false)
        {
            if (covers) {
                fixture.server.songsShareAlbumCover = true;
                fixture.server.coverImages.insert(QStringLiteral("al-al0-0"), pngOf(QColor(200, 50, 40)));
            }
            if (!fixture.load()) {
                return false;
            }
            fixture.window->resize(1200, 800);
            return fixture.connectToServer() && fixture.activate();
        }

        QQuickItem *strip() const
        {
            return itemNamed(fixture.window, QStringLiteral("visualiserStrip"));
        }

        QQuickItem *backdrop() const
        {
            return itemNamed(fixture.window, QStringLiteral("visualiserBarBackdrop"));
        }

        /// The visualiser as QML sees it. A test reads its properties here.
        QObject *visualiserObject()
        {
            return fixture.visualiserObject();
        }

        /// The value of an expression of the QML of the strip.
        QVariant evaluate(const QString &expression) const
        {
            QQmlExpression e(qmlContext(strip()), strip(), expression);
            const QVariant value = e.evaluate();
            if (e.hasError()) {
                qWarning() << e.error().toString();
            }
            return value;
        }
    };

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
        QVERIFY(m_config.isValid());
    }

    void itIsOffByDefaultWithoutAStripAndWithoutAFilter()
    {
        Run run(m_config.filePath(QStringLiteral("off")));
        QVERIFY(run.start());
        QVERIFY(!Testing::prop<bool>(run.visualiserObject(), "enabled"));
        QQuickItem *strip = run.strip();
        QQuickItem *backdrop = run.backdrop();
        QVERIFY(strip);
        QVERIFY(backdrop);
        QVERIFY(!strip->isVisible());
        QVERIFY(!backdrop->isVisible());
        QTest::qWait(300);
        QVERIFY(!run.fixture.visualiser->filterActive());
        QVERIFY(!Testing::core_analysis_enabled());
        QVERIFY(!run.fixture.visualiser->running());
        QVERIFY(!Testing::prop<bool>(run.visualiserObject(), "watching"));
    }

    void turningItOnShowsTheStripAndAddsTheFilter()
    {
        Run run(m_config.filePath(QStringLiteral("on")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        QQuickItem *backdrop = run.backdrop();
        QQuickItem *strip = run.strip();
        QVERIFY(backdrop);
        QVERIFY(strip);
        QTRY_VERIFY(backdrop->isVisible());
        QVERIFY(!strip->isVisible());
        QTRY_VERIFY(Testing::prop<bool>(run.visualiserObject(), "watching"));
        QVERIFY(run.fixture.visualiser->filterActive());
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        QTRY_VERIFY(strip->isVisible());
        QVERIFY(strip->width() > 50);
        QVERIFY(strip->height() > 5);
        run.fixture.visualiser->setEnabled(false);
        QTRY_VERIFY(!strip->isVisible());
        QTRY_VERIFY(!backdrop->isVisible());
        QVERIFY(!run.fixture.visualiser->filterActive());
        QVERIFY(!Testing::prop<bool>(run.visualiserObject(), "watching"));
    }

    void aClickGoesToTheNextStyle()
    {
        Run run(m_config.filePath(QStringLiteral("click")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        QQuickItem *strip = run.strip();
        QTRY_VERIFY(strip->isVisible());
        const int styleCount = static_cast<int>(run.fixture.visualiser->styleNamesValue().size());
        QVERIFY(styleCount >= 10);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 0);
        for (int step = 1; step < styleCount; ++step) {
            click(run.fixture.window, strip);
            QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), step);
        }
        click(run.fixture.window, strip);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 0);
    }

    void theKeyboardReachesTheStrip()
    {
        Run run(m_config.filePath(QStringLiteral("keys")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        QQuickItem *strip = run.strip();
        QTRY_VERIFY(strip->isVisible());
        QVERIFY(strip->activeFocusOnTab());
        strip->forceActiveFocus(Qt::TabFocusReason);
        QTRY_VERIFY(strip->hasActiveFocus());
        QTest::keyClick(run.fixture.window, Qt::Key_Return);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 1);
        QTest::keyClick(run.fixture.window, Qt::Key_Enter);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 2);
        QTest::keyClick(run.fixture.window, Qt::Key_Space);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 3);
        // A key press must not do more than one step.
        QTest::keyClick(run.fixture.window, Qt::Key_Space);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 4);
        QVERIFY(run.evaluate(QStringLiteral("visualFocus")).toBool());
    }

    void theStripIsDecorationWithAToolTip()
    {
        Run run(m_config.filePath(QStringLiteral("access")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        QTRY_VERIFY(run.strip()->isVisible());
        QVERIFY(run.evaluate(QStringLiteral("Accessible.ignored")).toBool());
        QCOMPARE(run.evaluate(QStringLiteral("QQC2.ToolTip.text")).toString(), Testing::prop<QString>(run.visualiserObject(), "styleName"));
        run.fixture.visualiser->nextStyle();
        QCOMPARE(run.evaluate(QStringLiteral("QQC2.ToolTip.text")).toString(), Testing::prop<QString>(run.visualiserObject(), "styleName"));
        QVERIFY(!Testing::prop<QString>(run.visualiserObject(), "styleName").isEmpty());
    }

    void theStripDoesNotMoveOrResizeTheOtherItemsOfTheBar()
    {
        Run run(m_config.filePath(QStringLiteral("geometry")));
        QVERIFY(run.start());
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        // A song with all three lines of text is the case with the most height.
        run.fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.controllerObject(), "hasSong"));
        for (const QSize &size : {QSize(1200, 800), QSize(900, 700), QSize(640, 600)}) {
            run.fixture.visualiser->setEnabled(false);
            run.fixture.window->resize(size);
            QTest::qWait(250);
            const BarGeometry before = barGeometry(run.fixture.window);
            QVERIFY(!before.text.isEmpty());
            QVERIFY(!before.buttons.isEmpty());
            QVERIFY(!before.seek.isEmpty());
            run.fixture.visualiser->setEnabled(true);
            QTRY_VERIFY(run.strip()->isVisible());
            QTest::qWait(250);
            // Every item of the bar has the same place and the same size.
            const BarGeometry after = barGeometry(run.fixture.window);
            QVERIFY2(after.text == before.text, qPrintable(QStringLiteral("text box moved at %1").arg(size.width())));
            QVERIFY2(after.buttons == before.buttons, qPrintable(QStringLiteral("buttons moved at %1").arg(size.width())));
            QVERIFY2(after.favorite == before.favorite, qPrintable(QStringLiteral("heart moved at %1").arg(size.width())));
            QVERIFY2(after.seek == before.seek, qPrintable(QStringLiteral("seek bar moved at %1").arg(size.width())));
            QVERIFY2(after.speed == before.speed, qPrintable(QStringLiteral("speed moved at %1").arg(size.width())));
            QVERIFY2(after.volume == before.volume, qPrintable(QStringLiteral("volume moved at %1").arg(size.width())));
            // The strip is below the slider, under the same width.
            const QRectF strip(run.strip()->mapToScene(QPointF(0, 0)), QSizeF(run.strip()->width(), run.strip()->height()));
            QVERIFY(strip.width() > 50);
            QVERIFY(strip.height() > 5);
            QVERIFY2(strip.top() >= after.seek.bottom(), qPrintable(QStringLiteral("strip at %1, slider ends at %2").arg(strip.top()).arg(after.seek.bottom())));
            QVERIFY(strip.left() >= after.seek.left() && strip.right() <= after.seek.right());
            QVERIFY(strip.bottom() <= after.buttons.bottom() + 20);
        }
    }

    void aNarrowBarHasNoStripAndNoFilter()
    {
        Run run(m_config.filePath(QStringLiteral("narrow")));
        QVERIFY(run.start());
        run.fixture.visualiser->setShowInBottomBarBackdrop(false);
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        run.fixture.visualiser->setEnabled(true);
        QTRY_VERIFY(run.fixture.visualiser->filterActive());
        run.fixture.window->resize(500, 600);
        QTRY_VERIFY(!run.strip()->isVisible());
        QTRY_VERIFY(!run.fixture.visualiser->filterActive());
        run.fixture.window->resize(1000, 600);
        QTRY_VERIFY(run.strip()->isVisible());
        QTRY_VERIFY(run.fixture.visualiser->filterActive());
    }

    void theColourFollowsTheThemeAndKeepsTheContrast()
    {
        Run run(m_config.filePath(QStringLiteral("colour")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        QQuickItem *strip = run.strip();
        QTRY_VERIFY(strip->isVisible());
        auto *view = strip->property("contentItem").value<QQuickItem *>();
        QVERIFY(view);
        auto *canvas = view->property("canvas").value<QQuickItem *>();
        QVERIFY(canvas);
        const QColor highlight = run.evaluate(QStringLiteral("Kirigami.Theme.highlightColor")).value<QColor>();
        const QColor background = run.evaluate(QStringLiteral("Kirigami.Theme.backgroundColor")).value<QColor>();
        QCOMPARE(canvas->property("color").value<QColor>(), highlight);
        QCOMPARE(canvas->property("backgroundColor").value<QColor>(), background);
        auto contrastRatio = [](const QColor &a, const QColor &b) -> double {
            return Testing::theme_contrast_ratio(a.rgb(), b.rgb());
        };
        const QColor readableTheme = run.fixture.visualiser->readable(highlight, background);
        QVERIFY(contrastRatio(readableTheme, background) >= 3.0);
        if (contrastRatio(highlight, background) >= 3.0) {
            QCOMPARE(readableTheme, highlight);
        }
        // Custom colour and gradient settings are applied on the controller and readable keeps contrast.
        run.fixture.visualiser->setColourMode(kCustomColourMode);
        run.fixture.visualiser->setCustomColour(QColor(0x10, 0x20, 0x60));
        const QColor custom = run.fixture.visualiser->readable(run.fixture.visualiser->customColourValue(), background);
        QVERIFY(contrastRatio(custom, background) >= 3.0);
        run.fixture.visualiser->setGradient(true);
        run.fixture.visualiser->setSecondColour(QColor(0x80, 0x10, 0x10));
        QVERIFY(run.fixture.visualiser->secondColourValue() != run.fixture.visualiser->customColourValue());
    }

    void theThemeColourFollowsTheCoverOfTheDynamicTheme()
    {
        Run run(m_config.filePath(QStringLiteral("dynamic")));
        QVERIFY(run.start(true));
        run.fixture.visualiser->setEnabled(true);
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        QTRY_VERIFY(run.strip()->isVisible());
        auto *view = run.strip()->property("contentItem").value<QQuickItem *>();
        QVERIFY(view);
        const QColor before = view->property("color").value<QColor>();
        run.fixture.settings.setDynamicTheme(true);
        run.fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QTest::qWait(150);
        const QColor after = view->property("color").value<QColor>();
        QVERIFY2(after != before, qPrintable(before.name() + QStringLiteral(" ") + after.name()));
        const QColor background = run.evaluate(QStringLiteral("Kirigami.Theme.backgroundColor")).value<QColor>();
        const QColor readableAfter = run.fixture.visualiser->readable(after, background);
        QVERIFY(Testing::theme_contrast_ratio(readableAfter.rgb(), background.rgb()) >= 3.0);
    }

    void hidingTheWindowRemovesTheFilter()
    {
        Run run(m_config.filePath(QStringLiteral("hide")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        QTRY_VERIFY(run.fixture.visualiser->filterActive());
        run.fixture.window->hide();
        QTRY_VERIFY(!run.fixture.visualiser->filterActive());
        QVERIFY(!run.fixture.visualiser->running());
        run.fixture.window->show();
        QTRY_VERIFY(run.fixture.visualiser->filterActive());
    }

    void minimisingTheWindowRemovesTheFilter()
    {
        Run run(m_config.filePath(QStringLiteral("minimise")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        QTRY_VERIFY(run.fixture.visualiser->filterActive());
        run.fixture.window->showMinimized();
        if (run.fixture.window->visibility() != QWindow::Minimized) {
            QSKIP("The offscreen platform does not minimise a window.");
        }
        QTRY_VERIFY(!run.fixture.visualiser->filterActive());
        run.fixture.window->showNormal();
        QTRY_VERIFY(run.fixture.visualiser->filterActive());
    }

    void theSettingsPageSwitchesTheVisualiser()
    {
        Run run(m_config.filePath(QStringLiteral("settings")));
        QVERIFY(run.start());
        QVERIFY(QMetaObject::invokeMethod(run.fixture.window, "openSettings", Q_ARG(QString, QStringLiteral("visualiser"))));
        auto *settings = run.fixture.window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
        QVERIFY(settings);
        QTRY_VERIFY(settings->isVisible());
        QQuickItem *toggle = nullptr;
        QTRY_VERIFY((toggle = itemNamed(settings, QStringLiteral("visualiserEnabledBox"))) != nullptr);
        QVERIFY(!toggle->property("checked").toBool());
        // The other options are not available while the visualiser is off.
        QQuickItem *styleBox = itemNamed(settings, QStringLiteral("visualiserStyleBox"));
        QVERIFY(styleBox);
        QVERIFY(!styleBox->isEnabled());
        QQuickItem *customButton = itemNamed(settings, QStringLiteral("visualiserCustomColourButton"));
        QVERIFY(customButton);
        QVERIFY(!customButton->isVisible()); // The theme colour is the default: no colour button.
        click(settings, toggle);
        QTRY_VERIFY(Testing::prop<bool>(run.visualiserObject(), "enabled"));
        QTRY_VERIFY(styleBox->isEnabled());
        QTRY_VERIFY(run.backdrop()->isVisible());

        run.fixture.visualiser->setStyle(2);
        QTRY_COMPARE(styleBox->property("currentIndex").toInt(), 2);
        run.fixture.visualiser->setColourMode(kCustomColourMode);
        QTRY_VERIFY(customButton->isVisible());
        QQuickItem *secondButton = itemNamed(settings, QStringLiteral("visualiserSecondColourButton"));
        QVERIFY(secondButton);
        QVERIFY(!secondButton->isVisible());
        run.fixture.visualiser->setGradient(true);
        QTRY_VERIFY(secondButton->isVisible());
    }

    void eachStyleHasShapesInTheStrip()
    {
        // The software backend of the offscreen platform has no custom scene graph nodes, so this test checks the shapes of the item, not the pixels.
        // The pixels are in tst_visualiseritem, which renders with a GPU context.
        Run run(m_config.filePath(QStringLiteral("shapes")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        run.fixture.visualiser->setShowInBottomBarStrip(true);
        QTRY_VERIFY(run.strip()->isVisible());
        auto *view = run.strip()->property("contentItem").value<QQuickItem *>();
        QVERIFY(view);
        auto *drawing = qobject_cast<Drawing *>(view->property("canvas").value<QQuickItem *>());
        QVERIFY(drawing);
        const auto frame = loudFrame();
        for (int step = 0; step < 20; ++step) {
            run.fixture.visualiser->applyFrame(frame, 0.033);
        }
        const int styleCount = static_cast<int>(run.fixture.visualiser->styleNamesValue().size());
        QVERIFY(styleCount >= 10);
        for (int style = 0; style < styleCount; ++style) {
            run.fixture.visualiser->setStyle(style);
            QTRY_COMPARE(Testing::prop<int>(drawing, "style"), style);
            const QList<QPointF> triangles = trianglePointsOf(drawing);
            QVERIFY2(triangles.size() >= 192, qPrintable(QStringLiteral("style %1 has %2 points").arg(style).arg(triangles.size())));
            for (const QPointF &vertex : triangles) {
                QVERIFY(vertex.x() >= 0.0 && vertex.x() <= drawing->width() && vertex.y() >= 0.0 && vertex.y() <= drawing->height());
            }
        }
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiVisualiser test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uivisualiser.moc"
