// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_visualiseritem.cpp to the Rust item VisualiserItem (crate flutterplay_desktop, module
// visualiser_item) and the Rust controller. The case names are the names of the C++ test. The item is rendered with OpenGL into a
// texture (QQuickRenderControl), because the software backend of the offscreen platform does not draw custom nodes. The test reads the
// pixels of the picture. With FLUTTERPLAY_SHOT_DIR set, the test also saves pictures of the strip in each style, with a synthetic signal.
//
// DIFFERENCES FROM tst_visualiseritem.cpp:
//  - The controller is the Rust object. It has no player here: the cases give the levels with applyFrame.
//  - The QSKIP of the C++ test stay (no OpenGL context, FLUTTERPLAY_SHOT_DIR). One case is new: the item clears its source when the
//    controller ends, and the contract of the type.
#include "flutterplay_desktop/src/testing.cxx.h"
#include "flutterplay_desktop/src/visualiser.cxxqt.h"
#include "flutterplay_desktop/src/visualiser_item.cxxqt.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/visualiserparts.h"

#include <KLocalizedString>
#include <KSharedConfig>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>

#include <QDir>
#include <QGuiApplication>
#include <QImage>
#include <QOffscreenSurface>
#include <QOpenGLContext>
#include <QOpenGLFramebufferObject>
#include <QPainter>
#include <QQuickGraphicsDevice>
#include <QQuickRenderControl>
#include <QQuickRenderTarget>
#include <QQuickWindow>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <cmath>
#include <memory>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
/// A signal of a few sine waves and noise, as the levels of one block. @p phase moves the tones.
constexpr int kBars = 32;
constexpr int kStyleCount = 10;

Rust::LevelFrame silentFrame()
{
    Rust::LevelFrame frame{};
    frame.band_db.fill(-120.0F);
    return frame;
}

Rust::LevelFrame syntheticFrame(double phase)
{
    Rust::LevelFrame frame = silentFrame();
    for (int band = 0; band < kBars; ++band) {
        // A falling spectrum, three tones that swing, and a noise floor.
        double db = -32.0 - band * 0.7;
        for (const auto &[centre, strength] : {std::pair{5.0, 14.0}, std::pair{13.0, 11.0}, std::pair{22.0, 9.0}}) {
            const double distance = band - centre;
            db += strength * std::exp(-distance * distance / 3.0) * (0.55 + 0.45 * std::sin(phase * (1.0 + centre / 9.0)));
        }
        db += 2.5 * std::sin(band * 12.9898 + phase * 7.0); // The noise.
        frame.band_db[band] = static_cast<float>(db);
    }
    const double wave = 0.45 * std::sin(phase * 5.0) + 0.25 * std::sin(phase * 13.0) + 0.1 * std::sin(phase * 41.0 + 1.0);
    frame.minimum = static_cast<float>(std::clamp(-std::abs(wave) - 0.08, -1.0, 0.0));
    frame.maximum = static_cast<float>(std::clamp(std::abs(wave) + 0.08, 0.0, 1.0));
    return frame;
}

bool near(const QColor &first, const QColor &second, int tolerance = 3)
{
    return std::abs(first.red() - second.red()) <= tolerance && std::abs(first.green() - second.green()) <= tolerance
        && std::abs(first.blue() - second.blue()) <= tolerance;
}

/// Renders items with the GPU scene graph into an image, without a window of the platform.
class GpuRenderer
{
public:
    ~GpuRenderer()
    {
        if (m_context.isValid() && m_surface.isValid()) {
            m_context.makeCurrent(&m_surface);
        }
        delete m_window;
        delete m_control;
        delete m_fbo;
    }

    /// False when the machine has no OpenGL context.
    bool init(const QSize &size)
    {
        QSurfaceFormat format;
        format.setDepthBufferSize(16);
        format.setStencilBufferSize(8);
        m_context.setFormat(format);
        if (!m_context.create()) {
            return false;
        }
        m_surface.setFormat(m_context.format());
        m_surface.create();
        if (!m_surface.isValid() || !m_context.makeCurrent(&m_surface)) {
            return false;
        }
        m_control = new QQuickRenderControl;
        m_window = new QQuickWindow(m_control);
        m_window->setGraphicsDevice(QQuickGraphicsDevice::fromOpenGLContext(&m_context));
        if (!m_control->initialize()) {
            return false;
        }
        m_fbo = new QOpenGLFramebufferObject(size, QOpenGLFramebufferObject::CombinedDepthStencil);
        m_window->setRenderTarget(QQuickRenderTarget::fromOpenGLTexture(m_fbo->texture(), m_fbo->size()));
        m_window->setGeometry(0, 0, size.width(), size.height());
        return true;
    }

    QQuickItem *root() const
    {
        return m_window->contentItem();
    }
    QQuickWindow *window() const
    {
        return m_window;
    }

    QImage render()
    {
        m_context.makeCurrent(&m_surface);
        m_control->polishItems();
        m_control->beginFrame();
        m_control->sync();
        m_control->render();
        m_control->endFrame();
        return m_fbo->toImage();
    }

private:
    QOpenGLContext m_context;
    QOffscreenSurface m_surface;
    QQuickRenderControl *m_control = nullptr;
    QQuickWindow *m_window = nullptr;
    QOpenGLFramebufferObject *m_fbo = nullptr;
};
} // namespace

class TestVisualiserItemRs : public QObject
{
    Q_OBJECT

private:
    static constexpr int kMargin = 10;
    QTemporaryDir m_config;
    int m_counter = 0;

    struct Fixture {
        QObject owner;
        Rust::VisualiserController *visualiser = nullptr;
    };

    std::unique_ptr<Fixture> makeFixture()
    {
        auto f = std::make_unique<Fixture>();
        f->visualiser = Shim::makeVisualiserController(KSharedConfig::openConfig(m_config.filePath(QStringLiteral("rc%1").arg(m_counter++)), KConfig::SimpleConfig), &f->owner);
        return f;
    }

    /// The item in the middle of a window that is larger by the margin on each side.
    struct Scene {
        GpuRenderer renderer;
        Rust::VisualiserItem *item = nullptr;
        QSize itemSize;

        bool start(const QSize &size, Rust::VisualiserController *source, const QColor &background)
        {
            itemSize = size;
            if (!renderer.init(size + QSize(2 * kMargin, 2 * kMargin))) {
                return false;
            }
            renderer.window()->setColor(background);
            item = new Rust::VisualiserItem;
            item->setParentItem(renderer.root());
            item->setPosition(QPointF(kMargin, kMargin));
            item->setSize(QSizeF(size));
            item->setBackgroundColor(background);
            item->setSource(source);
            return true;
        }
        QPoint at(int x, int y) const
        {
            return QPoint(kMargin + x, kMargin + y);
        }
    };

    static Rust::LevelFrame loudBand(int band, float db = -20.0F)
    {
        Rust::LevelFrame frame = silentFrame();
        frame.band_db[band] = db;
        frame.minimum = -0.8F;
        frame.maximum = 0.8F;
        return frame;
    }

    static void settle(Rust::VisualiserController *controller, const Rust::LevelFrame &frame)
    {
        for (int step = 0; step < 40; ++step) {
            controller->applyFrame(frame, 0.033);
        }
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QQuickWindow::setGraphicsApi(QSGRendererInterface::OpenGL);
        QVERIFY(m_config.isValid());
    }

    void barsStandOnTheLowerEdgeAndStayInsideTheItem()
    {
        auto f = makeFixture();
        const QColor background(0xef, 0xf0, 0xf1);
        const QColor ink(0x20, 0x40, 0xa0);
        Scene scene;
        if (!scene.start(QSize(320, 40), f->visualiser, background)) {
            QSKIP("No OpenGL context on this machine.");
        }
        f->visualiser->setBarCount(kBars);
        scene.item->setColor(ink);
        scene.item->setTipColor(ink);
        settle(f->visualiser, loudBand(10));
        const QImage image = scene.renderer.render();
        QCOMPARE(image.size(), QSize(340, 60));
        const double pitch = 320.0 / kBars;
        const int loud = static_cast<int>(pitch * 10.5);
        const int quiet = static_cast<int>(pitch * 20.5);
        // The loud bar is tall: ink at the lower edge and near the top. The silent bar is a line at the lower edge.
        QVERIFY(near(image.pixelColor(scene.at(loud, 39)), ink));
        QVERIFY(near(image.pixelColor(scene.at(loud, 10)), ink));
        QVERIFY(near(image.pixelColor(scene.at(quiet, 39)), ink));
        QVERIFY(near(image.pixelColor(scene.at(quiet, 30)), background));
        // Between two bars there is a gap.
        QVERIFY(near(image.pixelColor(scene.at(static_cast<int>(pitch * 11.0), 20)), background));
        // Nothing outside the item.
        for (int x = 0; x < image.width(); ++x) {
            for (int y = 0; y < image.height(); ++y) {
                const bool inside = x >= kMargin && x < kMargin + 320 && y >= kMargin && y < kMargin + 40;
                if (!inside) {
                    QVERIFY2(near(image.pixelColor(x, y), background, 0), qPrintable(QStringLiteral("a point outside the item changed: %1 %2").arg(x).arg(y)));
                }
            }
        }
    }

    void theGradientGoesFromTheBaseToTheTip()
    {
        auto f = makeFixture();
        const QColor background(0x20, 0x22, 0x26);
        const QColor base(0x20, 0x80, 0xe0);
        const QColor tip(0xe0, 0x80, 0x20);
        Scene scene;
        if (!scene.start(QSize(320, 40), f->visualiser, background)) {
            QSKIP("No OpenGL context on this machine.");
        }
        f->visualiser->setBarCount(kBars);
        f->visualiser->setColourMode(static_cast<int>(Rust::VisualiserController::VisualiserControllerColourMode::CustomGradient));
        f->visualiser->setCustomColour(base);
        f->visualiser->setSecondColour(tip);
        f->visualiser->setGradient(true);
        scene.item->setColor(base);
        scene.item->setTipColor(tip);
        settle(f->visualiser, loudBand(10, -15.0F)); // The full height.
        const QImage image = scene.renderer.render();
        const int x = static_cast<int>(320.0 / kBars * 10.5);
        const QColor low = image.pixelColor(scene.at(x, 38));
        const QColor high = image.pixelColor(scene.at(x, 1));
        QVERIFY2(near(low, base, 12), qPrintable(low.name()));
        QVERIFY2(near(high, tip, 12), qPrintable(high.name()));
        const QColor middle = image.pixelColor(scene.at(x, 20));
        QVERIFY(middle.red() > low.red() && middle.red() < high.red());
    }

    void mirroredBarsGoUpAndDownFromTheCentre()
    {
        auto f = makeFixture();
        const QColor background(0xff, 0xff, 0xff);
        const QColor ink(0x10, 0x10, 0x10);
        Scene scene;
        if (!scene.start(QSize(320, 40), f->visualiser, background)) {
            QSKIP("No OpenGL context on this machine.");
        }
        f->visualiser->setBarCount(kBars);
        scene.item->setStyle(2);
        scene.item->setColor(ink);
        scene.item->setTipColor(ink);
        settle(f->visualiser, loudBand(10, -15.0F));
        const QImage image = scene.renderer.render();
        const int x = static_cast<int>(320.0 / kBars * 10.5);
        QVERIFY(near(image.pixelColor(scene.at(x, 2)), ink));
        QVERIFY(near(image.pixelColor(scene.at(x, 37)), ink));
        QVERIFY(near(image.pixelColor(scene.at(x, 19)), ink));
        // A silent bar is a short line across the centre, not at an edge.
        const int quiet = static_cast<int>(320.0 / kBars * 20.5);
        QVERIFY(near(image.pixelColor(scene.at(quiet, 2)), background));
        QVERIFY(near(image.pixelColor(scene.at(quiet, 37)), background));
    }

    void theWaveformShowsTheNewestSamplesAtTheRightEdge()
    {
        auto f = makeFixture();
        const QColor background(0xff, 0xff, 0xff);
        const QColor ink(0x10, 0x10, 0x10);
        Scene scene;
        if (!scene.start(QSize(320, 40), f->visualiser, background)) {
            QSKIP("No OpenGL context on this machine.");
        }
        scene.item->setStyle(1);
        scene.item->setColor(ink);
        scene.item->setTipColor(ink);
        // Silence in the history, then loud blocks only at the end.
        for (int step = 0; step < 6; ++step) {
            f->visualiser->applyFrame(loudBand(3), 0.033);
        }
        const QImage image = scene.renderer.render();
        QVERIFY(near(image.pixelColor(scene.at(317, 6)), ink));
        QVERIFY(near(image.pixelColor(scene.at(317, 33)), ink));
        QVERIFY(near(image.pixelColor(scene.at(5, 6)), background)); // The old part is silent: only the centre line.
        QVERIFY(near(image.pixelColor(scene.at(5, 20)), ink) || near(image.pixelColor(scene.at(5, 19)), ink));
    }

    void theOpacityOfTheItemApplies()
    {
        auto f = makeFixture();
        const QColor background(0xff, 0xff, 0xff);
        const QColor ink(0x00, 0x00, 0x00);
        Scene scene;
        if (!scene.start(QSize(320, 40), f->visualiser, background)) {
            QSKIP("No OpenGL context on this machine.");
        }
        f->visualiser->setBarCount(kBars);
        scene.item->setColor(ink);
        scene.item->setTipColor(ink);
        scene.item->setOpacity(0.5);
        settle(f->visualiser, loudBand(10, -15.0F));
        const QImage image = scene.renderer.render();
        const QColor mixed = image.pixelColor(scene.at(static_cast<int>(320.0 / kBars * 10.5), 20));
        QVERIFY2(std::abs(mixed.red() - 128) < 6, qPrintable(mixed.name()));
    }

    void anItemWithoutASourceDrawsNothing()
    {
        const QColor background(0xff, 0xff, 0xff);
        Scene scene;
        if (!scene.start(QSize(100, 20), nullptr, background)) {
            QSKIP("No OpenGL context on this machine.");
        }
        const QImage image = scene.renderer.render();
        for (int x = 0; x < image.width(); ++x) {
            for (int y = 0; y < image.height(); ++y) {
                QVERIFY(near(image.pixelColor(x, y), background, 0));
            }
        }
    }

    /// New case: the item does not own its source. It reads nothing from a controller that ended.
    void theItemClearsItsSourceWhenTheControllerEnds()
    {
        const QColor background(0xff, 0xff, 0xff);
        Scene scene;
        auto f = makeFixture();
        if (!scene.start(QSize(100, 20), f->visualiser, background)) {
            QSKIP("No OpenGL context on this machine.");
        }
        QCOMPARE(scene.item->sourceValue(), f->visualiser);
        f.reset();
        QVERIFY(scene.item->sourceValue() == nullptr);
        // The picture of an item without a source is empty.
        const QImage image = scene.renderer.render();
        for (int x = 0; x < image.width(); ++x) {
            for (int y = 0; y < image.height(); ++y) {
                QVERIFY(near(image.pixelColor(x, y), background, 0));
            }
        }
    }

    /// New case: the Rust item has the contract of the C++ class (VisualiserItem.json).
    void theContractOfVisualiserItemStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/VisualiserItem.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "VisualiserItem.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(dumpContract(Rust::VisualiserItem::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }

    /// The pictures for the eye: the strip in the size of the bar, and a large view, in the light and the dark scheme, with the colours
    /// of the system, with the colours from a cover (dynamic theme), and with the colours of the user.
    void picturesOfTheStyles()
    {
        const QString directory = qEnvironmentVariable("FLUTTERPLAY_SHOT_DIR");
        if (directory.isEmpty()) {
            QSKIP("Set FLUTTERPLAY_SHOT_DIR to save the pictures.");
        }
        struct Mode {
            QString name;
            QColor background; ///< The colour of the bar.
            QColor accent; ///< The highlight colour of the theme.
            std::optional<QColor> second; ///< The tip colour of a gradient.
        };
        QList<Mode> modes;
        modes.append({QStringLiteral("system-light"), QColor(0xef, 0xf0, 0xf1), QColor(0x3d, 0xae, 0xe9), std::nullopt});
        modes.append({QStringLiteral("system-dark"), QColor(0x2a, 0x2e, 0x32), QColor(0x3d, 0xae, 0xe9), std::nullopt});
        const auto lightColours = Testing::theme_palette_light_colours(qRgb(200, 50, 40));
        const auto darkColours = Testing::theme_palette_dark_colours(qRgb(200, 50, 40));
        QCOMPARE(lightColours.size(), 60);
        QCOMPARE(darkColours.size(), 60);
        // Set 0 = window, set 4 = selection; index 0 in a set = background.
        modes.append({QStringLiteral("dynamic-light"), QColor::fromRgb(lightColours[0]), QColor::fromRgb(lightColours[40]), std::nullopt});
        modes.append({QStringLiteral("dynamic-dark"), QColor::fromRgb(darkColours[0]), QColor::fromRgb(darkColours[40]), std::nullopt});
        modes.append({QStringLiteral("custom-light"), QColor(0xef, 0xf0, 0xf1), QColor(0x2a, 0x6f, 0xdb), QColor(0xd9, 0x4a, 0x1e)});
        modes.append({QStringLiteral("custom-dark"), QColor(0x2a, 0x2e, 0x32), QColor(0x2a, 0x6f, 0xdb), QColor(0xf0, 0x8a, 0x30)});
        const QStringList styles{
            QStringLiteral("bars"),
            QStringLiteral("waveform"),
            QStringLiteral("mirrored"),
            QStringLiteral("segmented"),
            QStringLiteral("smooth-wave"),
            QStringLiteral("mirrored-wave"),
            QStringLiteral("circular"),
            QStringLiteral("stereo-vu"),
            QStringLiteral("dots"),
            QStringLiteral("oscilloscope"),
        };

        auto f = makeFixture();
        QDir().mkpath(directory);
        for (const QSize &size : {QSize(486, 18), QSize(720, 180)}) {
            const bool large = size.height() > 50;
            for (const Mode &mode : modes) {
                const QColor base = f->visualiser->readable(mode.accent, mode.background);
                const QColor tip = mode.second ? f->visualiser->readable(*mode.second, mode.background) : base;
                QVERIFY(Testing::theme_contrast_ratio(base.rgb(), mode.background.rgb()) >= 3.0);
                for (int style = 0; style < kStyleCount; ++style) {
                    Scene scene;
                    if (!scene.start(size, f->visualiser, mode.background)) {
                        QSKIP("No OpenGL context on this machine.");
                    }
                    scene.item->setStyle(style);
                    scene.item->setColor(base);
                    scene.item->setTipColor(tip);
                    f->visualiser->resetToDefaults();
                    for (int step = 0; step < 90; ++step) {
                        f->visualiser->applyFrame(syntheticFrame(step * 0.11), 0.033);
                    }
                    const QImage image = scene.renderer.render();
                    const QString name = QStringLiteral("viz-%1-%2%3").arg(styles[style], mode.name, large ? QStringLiteral("-large") : QString());
                    // The strip as a user sees it, and four times larger for the eye.
                    QVERIFY(image.save(QDir(directory).filePath(name + QStringLiteral(".png"))));
                    if (!large) {
                        QVERIFY(image.scaled(image.size() * 3, Qt::KeepAspectRatio, Qt::FastTransformation).save(QDir(directory).filePath(name + QStringLiteral("-zoom.png"))));
                    }
                }
            }
        }
    }
};

int main(int argc, char *argv[])
{
    // The offscreen platform selects the software backend of Qt Quick. The test renders into a texture of its own OpenGL context,
    // so it asks for the backend of the GPU.
    qputenv("QT_QUICK_BACKEND", "rhi");
    QGuiApplication app(argc, argv);
    TestVisualiserItemRs test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_visualiseritem.moc"
