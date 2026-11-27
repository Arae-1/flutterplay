// SPDX-License-Identifier: GPL-3.0-or-later
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QStyleHints>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Flutterplay;

class TestUiWheel : public QObject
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

    static QQuickItem *scrollView(QQuickItem *root)
    {
        const auto items = itemsBelow(root);
        for (QQuickItem *item : items) {
            if (item->isVisible() && item->metaObject()->indexOfProperty("contentY") >= 0 && item->property("contentHeight").toReal() > item->height() + 1
                && item->width() > 100) {
                return item;
            }
        }
        return nullptr;
    }

    /// One notch of a mouse wheel over the centre of an item. The distance is in pixels from the top of the content.
    static qreal wheelNotch(QQuickWindow *window, QQuickItem *view)
    {
        const qreal before = view->property("contentY").toReal();
        const QPointF local(view->width() / 2, view->height() / 2);
        const QPointF position = view->mapToScene(local);
        QWheelEvent event(position, window->mapToGlobal(position), QPoint(), QPoint(0, -120), Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false);
        QCoreApplication::sendEvent(window, &event);
        QTest::qWait(1500); // The view may animate to its target.
        return view->property("contentY").toReal() - before;
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(qEnvironmentVariable("FLUTTERPLAY_ICON_THEME", QStringLiteral("breeze")));
    }

    /// A notch of the wheel moves a grid of tall cells by half a row at the default setting, and follows the system setting, not by a few pixels.
    void albumGridMovesByHalfARow()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("flutterplayrc")), 12, 5, 5);
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        window->resize(900, 500);
        QObject *pageStack = window->property("pageStack").value<QObject *>();
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QQuickItem *view = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((view = scrollView(pageStack->property("currentItem").value<QQuickItem *>())) != nullptr, 10'000);
        QTest::qWait(300);
        const qreal lines = QGuiApplication::styleHints()->wheelScrollLines();
        const qreal expected = lines * view->property("cellHeight").toReal() / 6;
        QCOMPARE_GT(expected, 100.0);
        QVERIFY2(qAbs(wheelNotch(window, view) - expected) < 1.0, "a notch of the wheel does not move the grid by the expected distance");
    }

    /// The lists keep the distance of the system for a notch of the wheel.
    void songListMovesBySystemDistance()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("flutterplayrc2")), 12, 5, 5);
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        window->resize(900, 500);
        QObject *pageStack = window->property("pageStack").value<QObject *>();
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("SongsPage"))));
        QQuickItem *view = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((view = scrollView(pageStack->property("currentItem").value<QQuickItem *>())) != nullptr, 10'000);
        QTest::qWait(300);
        QCOMPARE_GT(wheelNotch(window, view), 30.0);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiWheel test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uiwheel.moc"
