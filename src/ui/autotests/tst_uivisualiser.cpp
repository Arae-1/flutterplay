// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the strip of the visualiser in the bar and of its settings page. The tests use the real QML of the application with the fake server,
// // on the offscreen platform. A test acts as the user does: clicks on the strip and presses keys. No test uses a real server.
#include "uifixture.h"

#if !ARAEPLAY_UI_RUST
#include "core/theme/hct.h"
#include "ui/glue/visualiseritem.h"
#else
#include "araeplay_desktop/src/testing.cxx.h"
#endif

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

using namespace Araeplay;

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

#if ARAEPLAY_UI_RUST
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
#else
// The C++ objects.
using Drawing = VisualiserItem;
constexpr int kCustomColourMode = static_cast<int>(VisualiserController::CustomColour);

/// A frame with one loud band. The other bands have no sound.
AnalysisFrame loudFrame()
{
    AnalysisFrame frame = AnalysisFrame::silent();
    frame.bandDb[10] = -20.0F;
    frame.minimum = -0.5F;
    frame.maximum = 0.5F;
    return frame;
}

/// The vertices of the triangles of the picture, as points.
QList<QPointF> trianglePointsOf(Drawing *drawing)
{
    QList<QPointF> points;
    for (const auto &vertex : drawing->triangles()) {
        points.append(QPointF(vertex.x, vertex.y));
    }
    return points;
}
#endif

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
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
        QVERIFY(m_config.isValid());
    }

    void itIsOffByDefaultWithoutAStripAndWithoutAFilter()
    {
        Run run(m_config.filePath(QStringLiteral("off")));
        QVERIFY(run.start());
        QVERIFY(!Testing::prop<bool>(run.visualiserObject(), "enabled"));
        QQuickItem *strip = run.strip();
        QVERIFY(strip);
        QVERIFY(!strip->isVisible());
        QTest::qWait(300);
        QVERIFY(!run.fixture.visualiser->filterActive());
#if ARAEPLAY_UI_RUST
        QVERIFY(!Testing::core_analysis_enabled());
#else
        QVERIFY(!run.fixture.playback.player()->analysisEnabled());
#endif
        QVERIFY(!run.fixture.visualiser->running());
        QVERIFY(!Testing::prop<bool>(run.visualiserObject(), "watching"));
    }

    void turningItOnShowsTheStripAndAddsTheFilter()
    {
        Run run(m_config.filePath(QStringLiteral("on")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        QQuickItem *strip = run.strip();
        QTRY_VERIFY(strip->isVisible());
        QVERIFY(strip->width() > 50);
        QVERIFY(strip->height() > 5);
        QTRY_VERIFY(Testing::prop<bool>(run.visualiserObject(), "watching"));
        QVERIFY(run.fixture.visualiser->filterActive());
        run.fixture.visualiser->setEnabled(false);
        QTRY_VERIFY(!strip->isVisible());
        QVERIFY(!run.fixture.visualiser->filterActive());
        QVERIFY(!Testing::prop<bool>(run.visualiserObject(), "watching"));
    }

    void aClickGoesToTheNextStyle()
    {
        Run run(m_config.filePath(QStringLiteral("click")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
        QQuickItem *strip = run.strip();
        QTRY_VERIFY(strip->isVisible());
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 0);
        click(run.fixture.window, strip);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 1);
        click(run.fixture.window, strip);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 2);
        click(run.fixture.window, strip);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 0);
    }

    void theKeyboardReachesTheStrip()
    {
        Run run(m_config.filePath(QStringLiteral("keys")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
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
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 0);
        // A key press must not do more than one step.
        QTest::keyClick(run.fixture.window, Qt::Key_Space);
        QCOMPARE(Testing::prop<int>(run.visualiserObject(), "style"), 1);
        QVERIFY(run.evaluate(QStringLiteral("visualFocus")).toBool());
    }

    void theStripIsDecorationWithAToolTip()
    {
        Run run(m_config.filePath(QStringLiteral("access")));
        QVERIFY(run.start());
        run.fixture.visualiser->setEnabled(true);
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
        QQuickItem *strip = run.strip();
        QTRY_VERIFY(strip->isVisible());
        auto *item = strip->property("contentItem").value<QQuickItem *>();
        QVERIFY(item);
        const QColor highlight = run.evaluate(QStringLiteral("Kirigami.Theme.highlightColor")).value<QColor>();
        const QColor background = run.evaluate(QStringLiteral("Kirigami.Theme.backgroundColor")).value<QColor>();
        const QColor drawn = item->property("color").value<QColor>();
        auto contrastRatio = [](const QColor &a, const QColor &b) -> double {
#if ARAEPLAY_UI_RUST
            return Testing::theme_contrast_ratio(a.rgb(), b.rgb());
#else
            return ColorScience::contrastRatio(a.rgb(), b.rgb());
#endif
        };
        QVERIFY(contrastRatio(drawn, background) >= 3.0);
        if (contrastRatio(highlight, background) >= 3.0) {
            QCOMPARE(drawn, highlight);
        }
        // A custom colour that has the contrast is drawn as it is. No gradient: both colours are the same.
        run.fixture.visualiser->setColourMode(kCustomColourMode);
        run.fixture.visualiser->setCustomColour(QColor(0x10, 0x20, 0x60));
        QTRY_COMPARE(item->property("color").value<QColor>().isValid(), true);
        const QColor custom = item->property("color").value<QColor>();
        QVERIFY(contrastRatio(custom, background) >= 3.0);
        QCOMPARE(item->property("tipColor").value<QColor>(), custom);
        run.fixture.visualiser->setGradient(true);
        run.fixture.visualiser->setSecondColour(QColor(0x80, 0x10, 0x10));
        QVERIFY(item->property("tipColor").value<QColor>() != item->property("color").value<QColor>());
    }

    void theThemeColourFollowsTheCoverOfTheDynamicTheme()
    {
        Run run(m_config.filePath(QStringLiteral("dynamic")));
        QVERIFY(run.start(true));
        run.fixture.visualiser->setEnabled(true);
        QTRY_VERIFY(run.strip()->isVisible());
        auto *item = run.strip()->property("contentItem").value<QQuickItem *>();
        const QColor before = item->property("color").value<QColor>();
        run.fixture.settings.setDynamicTheme(true);
        run.fixture.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY(Testing::prop<bool>(run.fixture.dynamicThemeObject(), "active"));
        QTest::qWait(150);
        const QColor after = item->property("color").value<QColor>();
        QVERIFY2(after != before, qPrintable(before.name() + QStringLiteral(" ") + after.name()));
        const QColor background = run.evaluate(QStringLiteral("Kirigami.Theme.backgroundColor")).value<QColor>();
#if ARAEPLAY_UI_RUST
        QVERIFY(Testing::theme_contrast_ratio(after.rgb(), background.rgb()) >= 3.0);
#else
        QVERIFY(ColorScience::contrastRatio(after.rgb(), background.rgb()) >= 3.0);
#endif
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
        QTRY_VERIFY(run.strip()->isVisible());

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
        QTRY_VERIFY(run.strip()->isVisible());
        auto *drawing = qobject_cast<Drawing *>(run.strip()->property("contentItem").value<QQuickItem *>());
        QVERIFY(drawing);
        const auto frame = loudFrame();
        for (int step = 0; step < 20; ++step) {
            run.fixture.visualiser->applyFrame(frame, 0.033);
        }
        for (int style = 0; style < kVisualiserStyleCount; ++style) {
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
