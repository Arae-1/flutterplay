// SPDX-License-Identifier: GPL-3.0-or-later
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

class TestUiSidebar : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    /// The visible items under "item" that show the text or the icon. A collapsed sidebar shows no text.
    static void collect(QQuickItem *item, const QString &text, const QString &icon, QList<QQuickItem *> &result)
    {
        if (!item->isVisible() || item->opacity() == 0) {
            return;
        }
        const bool match = (!text.isEmpty() && item->property("text").toString() == text)
            || (!icon.isEmpty() && item->property("source").toString() == icon);
        if (match && item->width() > 0 && item->height() > 0) {
            result << item;
        }
        const auto children = item->childItems();
        for (QQuickItem *child : children) {
            collect(child, text, icon, result);
        }
    }

    static QString describe(const QList<QQuickItem *> &items)
    {
        QStringList parts;
        for (QQuickItem *item : items) {
            const QRectF rect = item->mapRectToScene(QRectF(0, 0, item->width(), item->height()));
            parts << QStringLiteral("%1 at %2,%3").arg(QString::fromLatin1(item->metaObject()->className())).arg(rect.x()).arg(rect.y());
        }
        return parts.join(QLatin1Char('\n'));
    }

    /// Each entry of the sidebar is on the screen once. Its text is there when the sidebar is wide, and its icon always.
    /// "open" is false when the sidebar is closed: then nothing of it is on the screen.
    void checkEntries(QQuickWindow *window, const QString &name, bool open)
    {
        QTest::qWait(700);
        const QString directory = qEnvironmentVariable("FLUTTERPLAY_SHOT_DIR");
        if (!directory.isEmpty()) {
            QDir().mkpath(directory);
            QVERIFY(window->grabWindow().save(QDir(directory).filePath(name + QStringLiteral(".png"))));
        }
        const QObject *drawer = window->property("globalDrawer").value<QObject *>();
        const bool collapsed = drawer->property("collapsed").toBool();
        const QList<QPair<QString, QString>> entries{{QStringLiteral("Artists"), QStringLiteral("view-media-artist")},
                                                      {QStringLiteral("Songs"), QStringLiteral("view-media-track")},
                                                      {QStringLiteral("Genres"), QStringLiteral("tag-symbolic")},
                                                      {QStringLiteral("Playlists"), QStringLiteral("view-media-playlist")},
                                                      {QStringLiteral("Favorites"), QStringLiteral("emblem-favorite-symbolic")},
                                                      {QStringLiteral("History"), QStringLiteral("view-history")},
                                                      {QStringLiteral("Statistics"), QStringLiteral("view-statistics")},
                                                      {QStringLiteral("Listen together"), QStringLiteral("system-users")},
                                                      {QStringLiteral("Bookmarks"), QStringLiteral("bookmarks")},
                                                      {QStringLiteral("Radio"), QStringLiteral("radio")}};
        for (const auto &[text, icon] : entries) {
            QList<QQuickItem *> texts;
            collect(window->contentItem(), text, QString(), texts);
            QVERIFY2(texts.size() == (open && !collapsed ? 1 : 0), qPrintable(QStringLiteral("%1: text \"%2\" is on the screen %3 times\n%4").arg(name, text).arg(texts.size()).arg(describe(texts))));
            QList<QQuickItem *> icons;
            collect(window->contentItem(), QString(), icon, icons);
            QVERIFY2(icons.size() == (open ? 1 : 0), qPrintable(QStringLiteral("%1: icon \"%2\" is on the screen %3 times\n%4").arg(name, icon).arg(icons.size()).arg(describe(icons))));
        }
        for (const QString &absent : {QStringLiteral("My playlists"), QStringLiteral("Shared playlists")}) {
            QList<QQuickItem *> texts;
            collect(window->contentItem(), absent, QString(), texts);
            QVERIFY2(texts.isEmpty(), qPrintable(QStringLiteral("%1: text \"%2\" is on the screen %3 times\n%4").arg(name, absent).arg(texts.size()).arg(describe(texts))));
        }
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QIcon::setThemeName(qEnvironmentVariable("FLUTTERPLAY_ICON_THEME", QStringLiteral("breeze")));
    }

    /// The window starts without a profile and has its default size. The sidebar is on the screen after the sign-in.
    void sidebarAppearsAfterSignIn()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("flutterplayrc")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        QTest::qWait(300);
        checkEntries(window, QStringLiteral("before-sign-in"), false);
        QVERIFY(fixture.connectToServer());
        const QObject *drawer = window->property("globalDrawer").value<QObject *>();
        QVERIFY(drawer);
        checkEntries(window, QStringLiteral("after-sign-in"), true);
        QVERIFY(drawer->property("drawerOpen").toBool());
        // A new profile: the user forgets the server and signs in again.
        invoke(fixture.sessionObject(), "forgetServer");
        checkEntries(window, QStringLiteral("forgotten"), false);
        QVERIFY(fixture.connectToServer());
        checkEntries(window, QStringLiteral("after-second-sign-in"), true);
    }

    /// A wrong password first, then the right one.
    void sidebarAppearsAfterFailedSignIn()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("flutterplayrc")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        invoke(fixture.sessionObject(), "connectToServer", QStringLiteral("Home"), fixture.server.url().toString(), fixture.server.user, QStringLiteral("wrong"));
        invoke(fixture.sessionObject(), "confirmPlainHttp");
        QVERIFY(QTest::qWaitFor([&fixture]() { return !prop<QString>(fixture.sessionObject(), "errorMessage").isEmpty(); }, 15'000));
        checkEntries(window, QStringLiteral("failed"), false);
        QVERIFY(fixture.connectToServer());
        checkEntries(window, QStringLiteral("after-retry"), true);
    }

    void entriesAreOnTheScreenOnce()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("flutterplayrc")));
        QVERIFY(fixture.load());
        QQuickWindow *window = fixture.window;
        // A narrow window before the connection: the sidebar is modal and closed.
        window->resize(600, 700);
        QVERIFY(fixture.connectToServer());
        QObject *drawer = window->property("globalDrawer").value<QObject *>();
        QVERIFY(drawer);
        int step = 0;
        const auto name = [&step](const char *what, int width) {
            return QStringLiteral("%1-%2-%3").arg(QString::fromLatin1(what)).arg(width).arg(step++);
        };
        for (const int width : {600, 1400, 800, 360, 800, 1400, 500}) {
            window->resize(width, 700);
            checkEntries(window, name("resize", width), true);
        }
        // The side panel opens and closes at the different widths.
        setProp(fixture.settingsObject(), "sidePanelModule", QStringLiteral("queue"));
        for (const int width : {1400, 800, 360, 800}) {
            setProp(fixture.settingsObject(), "sidePanelVisible", true);
            window->resize(width, 700);
            checkEntries(window, name("panel", width), true);
            setProp(fixture.settingsObject(), "sidePanelVisible", false);
            checkEntries(window, name("nopanel", width), true);
        }
        // The user collapses and expands the sidebar, and closes and opens it.
        for (const int width : {1400, 360}) {
            window->resize(width, 700);
            for (const bool collapsed : {true, false, true}) {
                drawer->setProperty("collapsed", collapsed);
                checkEntries(window, name("collapsed", width), true);
            }
            drawer->setProperty("drawerOpen", false);
            checkEntries(window, name("closed", width), false);
            drawer->setProperty("drawerOpen", true);
            checkEntries(window, name("reopened", width), true);
        }
        // A modal sidebar: closed it shows nothing. Opened it shows each entry once.
        window->resize(1400, 700);
        drawer->setProperty("collapsed", false);
        drawer->setProperty("modal", true);
        drawer->setProperty("drawerOpen", false);
        checkEntries(window, name("modal-closed", 1400), false);
        drawer->setProperty("drawerOpen", true);
        checkEntries(window, name("modal-open", 1400), true);
        drawer->setProperty("drawerOpen", false);
        drawer->setProperty("modal", false);
        drawer->setProperty("drawerOpen", true);
        checkEntries(window, name("not-modal-again", 1400), true);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiSidebar test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uisidebar.moc"
