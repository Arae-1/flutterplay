// SPDX-License-Identifier: GPL-3.0-or-later
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDir>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QScopeGuard>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Flutterplay;
using Testing::invoke;
using Testing::invokeR;
using Testing::prop;
using Testing::setProp;

class TestUiPanel : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    static QStringList &loopMessages()
    {
        static QStringList messages;
        return messages;
    }

    static QQuickItem *find(QQuickItem *item, const QString &name)
    {
        if (item->objectName() == name) {
            return item;
        }
        const auto children = item->childItems();
        for (QQuickItem *child : children) {
            if (QQuickItem *found = find(child, name)) {
                return found;
            }
        }
        return nullptr;
    }

    static void collectTexts(QQuickItem *item, QStringList &result)
    {
        if (item->isVisible() && QByteArray(item->metaObject()->className()).contains("Text") && !item->property("text").toString().isEmpty()) {
            result << item->property("text").toString();
        }
        const auto children = item->childItems();
        for (QQuickItem *child : children) {
            collectTexts(child, result);
        }
    }

    static QObject *panel(QQuickWindow *window)
    {
        return window->property("contextDrawer").value<QObject *>();
    }

    static int panelWidth(QQuickWindow *window)
    {
        return qRound(panel(window)->property("width").toDouble());
    }

    static QQuickItem *handle(QQuickWindow *window)
    {
        return find(window->contentItem(), QStringLiteral("panelResizeHandle"));
    }

    static QPoint handleCenter(QQuickWindow *window)
    {
        QQuickItem *item = handle(window);
        return item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
    }

    /// The user presses the handle, moves the pointer by "dx" pixels and releases it.
    static void drag(QQuickWindow *window, int dx)
    {
        const QPoint start = handleCenter(window);
        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, start);
        for (int step = 1; step <= 4; ++step) {
            QTest::mouseMove(window, start + QPoint(dx * step / 4, 0));
        }
        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier, start + QPoint(dx, 0));
    }

    /// The widths of the panel and of the sidebar at ten turns of the event loop. They must be the same all the time.
    static bool stable(QQuickWindow *window, const QString &what)
    {
        QTest::qWait(700);
        const QObject *sidebar = window->property("globalDrawer").value<QObject *>();
        const int panelNow = panelWidth(window);
        const int sidebarNow = qRound(sidebar->property("width").toDouble());
        for (int turn = 0; turn < 10; ++turn) {
            QTest::qWait(20);
            QCoreApplication::processEvents();
            if (panelWidth(window) != panelNow || qRound(sidebar->property("width").toDouble()) != sidebarNow) {
                qWarning("%s: the width changes after it settled (panel %d to %d, sidebar %d to %d)", qPrintable(what), panelNow, panelWidth(window), sidebarNow,
                         qRound(sidebar->property("width").toDouble()));
                return false;
            }
        }
        return true;
    }

    void shot(QQuickWindow *window, const QString &name)
    {
        const QString directory = qEnvironmentVariable("FLUTTERPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QVERIFY(window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
    }

    void openPanel(UiFixture &fixture)
    {
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("queue"));
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        QTest::qWait(700);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(qEnvironmentVariable("FLUTTERPLAY_ICON_THEME", QStringLiteral("breeze")));
    }

    void handleResizesAndKeepsTheLimits()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("resize")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openPanel(fixture);
        const int minimum = panel(window)->property("minimumWidth").toInt();
        const int standard = panel(window)->property("defaultWidth").toInt();
        QVERIFY(handle(window));
        QQuickItem *area = handle(window)->childItems().last();
        QCOMPARE(QByteArray(area->metaObject()->className()).contains("MouseArea"), true);
        QCOMPARE(area->cursor().shape(), Qt::SplitHCursor);
        QCOMPARE(panelWidth(window), standard);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SidePanel")), 0);
        QVERIFY(stable(window, QStringLiteral("start")));
        shot(window, QStringLiteral("1400-default"));

        // A drag to the left makes the panel wider, and the setting keeps the width.
        drag(window, -100);
        QCOMPARE(panelWidth(window), standard + 100);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SidePanel")), standard + 100);
        QVERIFY(stable(window, QStringLiteral("drag")));

        // The limits: half of the window at most, the minimum at least.
        drag(window, -(handleCenter(window).x() - 1));
        QCOMPARE(panelWidth(window), 700);
        QVERIFY(stable(window, QStringLiteral("drag to maximum")));
        shot(window, QStringLiteral("1400-max"));
        drag(window, window->width() - handleCenter(window).x() - 1);
        QCOMPARE(panelWidth(window), minimum);
        QVERIFY(stable(window, QStringLiteral("drag to minimum")));
        shot(window, QStringLiteral("1400-min"));

        // The window shrinks: the panel follows the limit. It returns to the saved width when the window grows.
        drag(window, -150);
        const int chosen = panelWidth(window);
        QCOMPARE(chosen, minimum + 150);
        window->resize(600, 700);
        QVERIFY(stable(window, QStringLiteral("shrink")));
        QCOMPARE(panelWidth(window), 300);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SidePanel")), chosen);
        window->resize(1400, 700);
        QVERIFY(stable(window, QStringLiteral("grow")));
        QCOMPARE(panelWidth(window), chosen);

        // A double click resets the width.
        QTest::mouseDClick(window, Qt::LeftButton, Qt::NoModifier, handleCenter(window));
        QTest::qWait(100);
        QCOMPARE(panelWidth(window), standard);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SidePanel")), 0);
        QVERIFY(stable(window, QStringLiteral("reset")));

        // A click without a move changes nothing.
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, handleCenter(window));
        QCOMPARE(panelWidth(window), standard);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SidePanel")), 0);
    }

    void keysChangeTheWidth()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("keys")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openPanel(fixture);
        QVERIFY(fixture.activate());
        QQuickItem *item = handle(window);
        QVERIFY(item);
        QVERIFY(item->activeFocusOnTab());
        item->forceActiveFocus();
        QVERIFY(item->hasActiveFocus());
        const int standard = panelWidth(window);
        const int step = item->property("keyStep").toInt();
        QVERIFY(step > 0);
        QTest::keyClick(window, Qt::Key_Left);
        QCOMPARE(panelWidth(window), standard + step);
        QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SidePanel")), standard + step);
        QTest::keyClick(window, Qt::Key_Right);
        QTest::keyClick(window, Qt::Key_Right);
        QCOMPARE(panelWidth(window), standard - step);
        for (int i = 0; i < 50; ++i) {
            QTest::keyClick(window, Qt::Key_Right);
        }
        QCOMPARE(panelWidth(window), panel(window)->property("minimumWidth").toInt());
        QVERIFY(stable(window, QStringLiteral("keys")));
    }

    void savedWidthIsRestored()
    {
        const QString file = m_config.filePath(QStringLiteral("restore"));
        {
            UiFixture fixture(file);
            invoke(fixture.settingsObject(), "setColumnWidth", QStringLiteral("SidePanel"), 500);
            QVERIFY(fixture.load());
            fixture.window->resize(1400, 700);
            QVERIFY(fixture.connectToServer());
            openPanel(fixture);
            QCOMPARE(panelWidth(fixture.window), 500);
        }
        {
            // A saved width that is too large is clamped, and the setting stays as it is.
            UiFixture fixture(file);
            invoke(fixture.settingsObject(), "setColumnWidth", QStringLiteral("SidePanel"), 2000);
            QVERIFY(fixture.load());
            fixture.window->resize(1000, 700);
            QVERIFY(fixture.connectToServer());
            openPanel(fixture);
            QCOMPARE(panelWidth(fixture.window), 500);
            QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SidePanel")), 2000);
            fixture.window->resize(1400, 700);
            QVERIFY(stable(fixture.window, QStringLiteral("restore")));
            QCOMPARE(panelWidth(fixture.window), 700);
            QCOMPARE(invokeR<int>(fixture.settingsObject(), "columnWidth", QStringLiteral("SidePanel")), 2000);
        }
    }

    void tabsShowOnlyIcons()
    {
        // A binding loop in the panel is a warning of Qt. The test collects these warnings.
        loopMessages().clear();
        const QtMessageHandler previous = qInstallMessageHandler([](QtMsgType type, const QMessageLogContext &context, const QString &message) {
            if (message.contains(QLatin1String("Binding loop")) && message.contains(QLatin1String("SidePanel.qml"))) {
                loopMessages() << message;
            }
            Q_UNUSED(type)
            Q_UNUSED(context)
        });
        auto restore = qScopeGuard([previous]() {
            qInstallMessageHandler(previous);
        });
        UiFixture fixture(m_config.filePath(QStringLiteral("tabs")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        window->resize(window->minimumWidth(), 700);
        QVERIFY(fixture.connectToServer());
        openPanel(fixture);
        QVERIFY2(loopMessages().isEmpty(), qPrintable(loopMessages().join(QLatin1Char('\n'))));
        for (const QString &id : {QStringLiteral("queue"), QStringLiteral("nowplaying"), QStringLiteral("equalizer"), QStringLiteral("lyrics"), QStringLiteral("group")}) {
            QQuickItem *tab = find(window->contentItem(), QStringLiteral("panelTab_") + id);
            QVERIFY2(tab, qPrintable(id));
            QStringList texts;
            collectTexts(tab, texts);
            QVERIFY2(texts.isEmpty(), qPrintable(id + QLatin1Char(' ') + texts.join(QLatin1Char(','))));
            QQuickItem *bar = tab->parentItem();
            QVERIFY(bar);
            // The tab is inside the panel, also in the narrowest panel.
            const QRectF area = panel(window)->property("contentItem").value<QQuickItem *>()->mapRectToScene(QRectF(0, 0, panelWidth(window), 1));
            const QRectF rect = tab->mapRectToScene(QRectF(0, 0, tab->width(), tab->height()));
            QVERIFY2(rect.left() >= area.left() - 1 && rect.right() <= area.right() + 1, qPrintable(id));
            // The tooltip has the title of the module, and the accessible name is the same.
            const auto objects = tab->findChildren<QObject *>();
            QString tooltip;
            for (QObject *object : objects) {
                if (QByteArray(object->metaObject()->className()).contains("ToolTip")) {
                    tooltip = object->property("text").toString();
                }
            }
            QVERIFY2(!tooltip.isEmpty(), qPrintable(id));
            const QAccessibleInterface *accessible = QAccessible::queryAccessibleInterface(tab);
            QVERIFY(accessible);
            QCOMPARE(accessible->text(QAccessible::Name), tooltip);
        }
        shot(window, QStringLiteral("narrow-tabs"));
    }

    void widthStaysStableAfterChanges()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("loop")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openPanel(fixture);
        for (const int width : {1400, 800, window->minimumWidth(), 1000, 1400, 500, 1400}) {
            window->resize(width, 700);
            QVERIFY(stable(window, QStringLiteral("resize %1").arg(width)));
            drag(window, -37);
            QVERIFY(stable(window, QStringLiteral("drag at %1").arg(width)));
            drag(window, 61);
            QVERIFY(stable(window, QStringLiteral("drag back at %1").arg(width)));
        }
    }

    /// The module "Now playing" while a song plays. The width of its content must not change after the layout settled,
    /// at any height of the window. A scroll bar that appears and disappears changes the width, and so the height.
    void nowPlayingContentKeepsItsWidthWhilePlaying()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("nowplaying")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al1-0")}}, 2);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(fixture.controllerObject(), "playing"), 15'000);
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("nowplaying"));
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        QTest::qWait(700);
        QQuickItem *column = nullptr;
        QTRY_VERIFY((column = find(window->contentItem(), QStringLiteral("nowPlayingColumn"))) != nullptr);

        QStringList failures;
        for (const int panelWidth : {362}) {
            panel(window)->setProperty("preferredWidth", panelWidth);
            for (int height = 420; height <= 900; height += 4) {
                window->resize(1400, height);
                QTest::qWait(60);
                // Ten samples, one for each turn of 16 ms.
                QSet<int> widths;
                for (int turn = 0; turn < 10; ++turn) {
                    QTest::qWait(16);
                    widths.insert(qRound(column->width()));
                }
                if (widths.size() > 1) {
                    QStringList names;
                    for (const int value : widths) {
                        names << QString::number(value);
                    }
                    failures << QStringLiteral("panel %1, height %2: widths %3").arg(panelWidth).arg(height).arg(names.join(QLatin1Char('/')));
                }
            }
        }
        QVERIFY2(failures.isEmpty(), qPrintable(failures.join(QLatin1Char('\n'))));
    }

    void screenshots()
    {
        if (qEnvironmentVariable("FLUTTERPLAY_SHOT_DIR").isEmpty()) {
            QSKIP("No directory for the images.");
        }
        UiFixture fixture(m_config.filePath(QStringLiteral("shots")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        window->resize(1400, 700);
        QVERIFY(fixture.connectToServer());
        openPanel(fixture);
        for (const int width : {window->minimumWidth(), 800, 1400}) {
            window->resize(width, 700);
            QTest::qWait(700);
            QTest::mouseDClick(window, Qt::LeftButton, Qt::NoModifier, handleCenter(window));
            QTest::qWait(700);
            shot(window, QStringLiteral("w%1-default").arg(width));
            drag(window, -(handleCenter(window).x() - 1));
            QTest::qWait(700);
            shot(window, QStringLiteral("w%1-max").arg(width));
            drag(window, window->width() - handleCenter(window).x() - 1);
            QTest::qWait(700);
            shot(window, QStringLiteral("w%1-min").arg(width));
        }
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiPanel test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uipanel.moc"
