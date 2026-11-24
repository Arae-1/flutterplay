// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the settings window with the real QML of the application, the fake server, and the offscreen platform.
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <cmath>

using namespace Araeplay;

namespace
{
QStringList g_warnings;
QtMessageHandler g_previousHandler = nullptr;

void collectWarnings(QtMsgType type, const QMessageLogContext &context, const QString &message)
{
    if (type == QtWarningMsg || type == QtCriticalMsg || type == QtFatalMsg) {
        g_warnings.append(message);
    }
    g_previousHandler(type, context, message);
}
} // namespace

class TestUiSettings : public QObject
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

    static QQuickItem *itemNamed(QQuickWindow *window, const QString &name)
    {
        const auto items = itemsBelow(window->contentItem());
        for (QQuickItem *item : items) {
            if (item->objectName() == name) {
                return item;
            }
        }
        return nullptr;
    }

    static QQuickWindow *settingsWindow(QQuickWindow *window)
    {
        return window->findChild<QQuickWindow *>(QStringLiteral("settingsWindow"));
    }

    /// The quality of the offline downloads, as the offline page of the settings shows it: format "original" or a format and a bit rate.
    static bool offlineQualityIsOriginal(UiFixture &fixture)
    {
        return Testing::prop<QString>(fixture.offlineControllerObject(), "format") == QStringLiteral("original");
    }

    static QString offlineQualityKey(UiFixture &fixture)
    {
        if (offlineQualityIsOriginal(fixture)) {
            return QStringLiteral("original");
        }
        return Testing::prop<QString>(fixture.offlineControllerObject(), "format") + QLatin1Char('@')
            + QString::number(Testing::prop<int>(fixture.offlineControllerObject(), "bitRate"));
    }

    static bool openSettings(QQuickWindow *window, const QString &category)
    {
        return QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QString, category));
    }

    static void click(QQuickWindow *window, QQuickItem *item)
    {
        const QPoint point = item->mapToScene(QPointF(item->width() / 2, item->height() / 2)).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, point);
    }

    /// The page that the settings window shows.
    static QObject *currentPage(QQuickWindow *settings)
    {
        return settings->property("pageStack").value<QObject *>()->property("currentItem").value<QObject *>();
    }

    /// Confirm the dialog "Reset to defaults" of the page that the settings window shows.
    static void confirmReset(QQuickWindow *settings)
    {
        QObject *page = currentPage(settings);
        QVERIFY(page);
        auto *dialog = page->findChild<QObject *>(QStringLiteral("resetDialog"));
        QVERIFY(dialog);
        auto *confirm = dialog->findChild<QObject *>(QStringLiteral("resetConfirmAction"));
        QVERIFY(confirm);
        QVERIFY(QMetaObject::invokeMethod(confirm, "trigger"));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
        g_previousHandler = qInstallMessageHandler(collectWarnings);
    }

    void theWindowOpensOnceAndIsReused()
    {
        UiFixture fixture(configFile("once"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickWindow *window = fixture.window;

        QQuickWindow *settings = settingsWindow(window);
        QVERIFY(settings);
        QVERIFY(!settings->isVisible());
        // The window is not modal.
        QCOMPARE(settings->modality(), Qt::NonModal);

        QVERIFY(openSettings(window, QStringLiteral("audio")));
        QTRY_VERIFY(settings->isVisible());
        QCOMPARE(settings->property("currentCategory").toString(), QStringLiteral("audio"));
        QVERIFY(openSettings(window, QStringLiteral("playback")));
        QVERIFY(openSettings(window, QString()));
        QCOMPARE(settingsWindow(window), settings);
        QCOMPARE(settings->property("currentCategory").toString(), QStringLiteral("playback"));
        int settingsWindows = 0;
        for (QWindow *other : QGuiApplication::allWindows()) {
            settingsWindows += other->objectName() == QLatin1String("settingsWindow");
        }
        QCOMPARE(settingsWindows, 1);

        // The main window stays usable while the settings are open: it has its own focus and takes input.
        QVERIFY(window->isVisible());

        // Close the window. The shortcut of the main window opens the same window again.
        settings->close();
        QTRY_VERIFY(!settings->isVisible());
        QTest::keyClick(window, Qt::Key_Comma, Qt::ControlModifier);
        QTRY_VERIFY(settings->isVisible());
        QCOMPARE(settingsWindow(window), settings);
        QCOMPARE(settings->property("currentCategory").toString(), QStringLiteral("playback"));
    }

    void theButtonInTheHeaderOpensTheWindow()
    {
        UiFixture fixture(configFile("button"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        QQuickItem *button = nullptr;
        QTRY_VERIFY((button = itemNamed(fixture.window, QStringLiteral("settingsButton"))) != nullptr);
        click(fixture.window, button);
        QTRY_VERIFY(settingsWindow(fixture.window)->isVisible());
    }

    void everyCategoryLoadsWithoutWarnings()
    {
        UiFixture fixture(configFile("categories"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        g_warnings.clear();

        QQuickWindow *settings = settingsWindow(fixture.window);
        QVERIFY(settings);
        const QStringList categories{
            QStringLiteral("general"), QStringLiteral("playback"), QStringLiteral("audio"), QStringLiteral("library"), QStringLiteral("offline"),
            QStringLiteral("discord"), QStringLiteral("shortcuts"), QStringLiteral("server")};
        for (const QString &category : categories) {
            QVERIFY(openSettings(fixture.window, category));
            QTRY_COMPARE(settings->property("currentCategory").toString(), category);
            QTest::qWait(300);
            const QImage image = settings->grabWindow();
            QVERIFY2(!image.isNull(), qPrintable(category));
            QVERIFY2(currentPage(settings) != nullptr, qPrintable(category));
        }
        QVERIFY2(g_warnings.isEmpty(), qPrintable(g_warnings.join(QLatin1Char('\n'))));
    }

    void withoutAServerOnlyTheLocalCategoriesExist()
    {
        UiFixture fixture(configFile("noserver"));
        QVERIFY(fixture.load());
        QQuickWindow *settings = settingsWindow(fixture.window);
        QVERIFY(settings);
        QVERIFY(openSettings(fixture.window, QStringLiteral("server")));
        QCOMPARE(settings->property("currentCategory").toString(), QStringLiteral("general"));
        // The entry of the category "Offline" is there only with a server.
        QVERIFY(openSettings(fixture.window, QStringLiteral("offline")));
        QCOMPARE(settings->property("currentCategory").toString(), QStringLiteral("general"));
        const auto entryVisible = [&settings]() {
            for (QObject *action : settings->findChildren<QObject *>(QStringLiteral("offlineCategory"))) {
                if (action->property("visible").toBool()) {
                    return true;
                }
            }
            return false;
        };
        QVERIFY(!entryVisible());

        // When the server goes away while the window shows its category, the window goes back to the first category.
        QVERIFY(fixture.connectToServer());
        QTRY_VERIFY(entryVisible());
        QVERIFY(openSettings(fixture.window, QStringLiteral("server")));
        QCOMPARE(settings->property("currentCategory").toString(), QStringLiteral("server"));
        Testing::invoke(fixture.sessionObject(), "forgetServer");
        QTRY_COMPARE(settings->property("currentCategory").toString(), QStringLiteral("general"));
        QTRY_VERIFY(!entryVisible());

        // The same for the category "Offline".
        QVERIFY(fixture.connectToServer());
        QVERIFY(openSettings(fixture.window, QStringLiteral("offline")));
        QCOMPARE(settings->property("currentCategory").toString(), QStringLiteral("offline"));
        Testing::invoke(fixture.sessionObject(), "forgetServer");
        QTRY_COMPARE(settings->property("currentCategory").toString(), QStringLiteral("general"));
    }

    void theOfflineCategoryWritesTheQuality()
    {
        UiFixture fixture(configFile("offlinequality"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(openSettings(fixture.window, QStringLiteral("offline")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *format = nullptr;
        QQuickItem *bitRate = nullptr;
        QTRY_VERIFY((format = itemNamed(settings, QStringLiteral("offlineFormatBox"))) != nullptr);
        QTRY_VERIFY((bitRate = itemNamed(settings, QStringLiteral("offlineBitRateBox"))) != nullptr);
        QVERIFY(currentPage(settings)->property("resettable").isValid());
        QVERIFY(!currentPage(settings)->property("resettable").toBool());

        // The default is the original file. The bit rate does not apply to it.
        QVERIFY(offlineQualityIsOriginal(fixture));
        QCOMPARE(format->property("currentText").toString(), QStringLiteral("Original file"));
        QVERIFY(!bitRate->isEnabled());

        // The first choice of a format uses 192 kbit/s. The list is original, mp3, opus, aac.
        QVERIFY(QMetaObject::invokeMethod(format, "activated", Q_ARG(int, 1)));
        QCOMPARE(offlineQualityKey(fixture), QStringLiteral("mp3@192"));
        QTRY_VERIFY(bitRate->isEnabled());
        QTRY_COMPARE(format->property("currentText").toString(), QStringLiteral("MP3"));
        QTRY_COMPARE(bitRate->property("currentText").toString(), QStringLiteral("192 kbit/s"));

        // The list of bit rates is 64, 96, 128, 192, 256, 320.
        QVERIFY(QMetaObject::invokeMethod(bitRate, "activated", Q_ARG(int, 4)));
        QCOMPARE(offlineQualityKey(fixture), QStringLiteral("mp3@256"));
        QTRY_COMPARE(bitRate->property("currentText").toString(), QStringLiteral("256 kbit/s"));

        // Another format keeps the bit rate.
        QVERIFY(QMetaObject::invokeMethod(format, "activated", Q_ARG(int, 2)));
        QCOMPARE(offlineQualityKey(fixture), QStringLiteral("opus@256"));
        QTRY_COMPARE(format->property("currentText").toString(), QStringLiteral("Opus"));

        // Back to the original file.
        QVERIFY(QMetaObject::invokeMethod(format, "activated", Q_ARG(int, 0)));
        QVERIFY(offlineQualityIsOriginal(fixture));
        QTRY_VERIFY(!bitRate->isEnabled());
    }

    void theGeneralCategorySwitchesTheRestoreOfTheQueue()
    {
        UiFixture fixture(configFile("restore"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("general")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("restoreQueueBox"))) != nullptr);
        QVERIFY(box->property("checked").toBool());
        QVERIFY(Testing::prop<bool>(fixture.playbackObject(), "restoreQueue"));
        click(settings, box);
        QVERIFY(!Testing::prop<bool>(fixture.playbackObject(), "restoreQueue"));
        QVERIFY(!box->property("checked").toBool());

        // The reset asks first and then sets the default.
        confirmReset(settings);
        QVERIFY(Testing::prop<bool>(fixture.playbackObject(), "restoreQueue"));
        QTRY_VERIFY(box->property("checked").toBool());
    }

    void thePlaybackCategorySwitchesTheNotificationForSongs()
    {
        UiFixture fixture(configFile("notifysong"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("playback")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("notifyOnSongChangeBox"))) != nullptr);
        QVERIFY(box->property("checked").toBool());

        click(settings, box);
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "notifyOnSongChange"));
        QVERIFY(!box->property("checked").toBool());

        // The reset asks first and then sets the default.
        confirmReset(settings);
        QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "notifyOnSongChange"));
        QTRY_VERIFY(box->property("checked").toBool());
    }

    void thePlaybackCategorySwitchesTheLyricsLookupOnLrclib()
    {
        const QString file = configFile("lyricslookup");
        {
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QVERIFY(openSettings(fixture.window, QStringLiteral("playback")));
            QQuickWindow *settings = settingsWindow(fixture.window);
            QQuickItem *box = nullptr;
            QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("lyricsLookupBox"))) != nullptr);
            // The lookup is off by default.
            QVERIFY(!box->property("checked").toBool());
            QVERIFY(!Testing::prop<bool>(fixture.lyricsObject(), "lookupOnLrclib"));

            click(settings, box);
            QVERIFY(Testing::prop<bool>(fixture.lyricsObject(), "lookupOnLrclib"));
            QVERIFY(box->property("checked").toBool());
        }
        {
            // The next start reads the stored value.
            UiFixture fixture(file);
            QVERIFY(fixture.load());
            QVERIFY(Testing::prop<bool>(fixture.lyricsObject(), "lookupOnLrclib"));
            QVERIFY(openSettings(fixture.window, QStringLiteral("playback")));
            QQuickWindow *settings = settingsWindow(fixture.window);
            QQuickItem *box = nullptr;
            QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("lyricsLookupBox"))) != nullptr);
            QVERIFY(box->property("checked").toBool());

            // The reset asks first and then sets the default.
            confirmReset(settings);
            QVERIFY(!Testing::prop<bool>(fixture.lyricsObject(), "lookupOnLrclib"));
            QTRY_VERIFY(!box->property("checked").toBool());
        }
    }

    void thePlaybackCategorySwitchesTheNotificationForGroupEvents()
    {
        UiFixture fixture(configFile("notifygroup"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("playback")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("notifyGroupEventsBox"))) != nullptr);
        QVERIFY(box->property("checked").toBool());

        click(settings, box);
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "notifyGroupEvents"));

        confirmReset(settings);
        QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "notifyGroupEvents"));
        QTRY_VERIFY(box->property("checked").toBool());
    }

    void theGeneralCategorySwitchesCloseToTray()
    {
        UiFixture fixture(configFile("closetotray"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("general")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("closeToTrayBox"))) != nullptr);
        QVERIFY(box->isEnabled());
        QVERIFY(!box->property("checked").toBool());
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "closeToTray"));

        click(settings, box);
        QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "closeToTray"));
        QVERIFY(box->property("checked").toBool());

        // The reset asks first and then sets the default.
        confirmReset(settings);
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "closeToTray"));
        QTRY_VERIFY(!box->property("checked").toBool());
    }

    void theGeneralCategorySwitchesArtistImages()
    {
        UiFixture fixture(configFile("artistimages"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("general")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("artistImagesBox"))) != nullptr);
        QVERIFY(!box->property("checked").toBool());
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "artistImages"));

        click(settings, box);
        QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "artistImages"));
        QVERIFY(box->property("checked").toBool());

        confirmReset(settings);
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "artistImages"));
        QTRY_VERIFY(!box->property("checked").toBool());
    }

    void theGeneralCategorySwitchesArtistInfoAndNotTheImages()
    {
        UiFixture fixture(configFile("artistinfo"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("general")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("artistInfoBox"))) != nullptr);
        // The option is off at first, and it has its own switch next to the one of the images.
        QVERIFY(!box->property("checked").toBool());
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "artistInfo"));
        QCOMPARE(box->property("text").toString(), QStringLiteral("Show artist info"));
        QVERIFY(itemNamed(settings, QStringLiteral("artistImagesBox")) != box);

        click(settings, box);
        QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "artistInfo"));
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "artistImages"));
        QVERIFY(box->property("checked").toBool());

        confirmReset(settings);
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "artistInfo"));
        QTRY_VERIFY(!box->property("checked").toBool());
    }

    void closeToTrayIsOffWhenNoTrayIsAvailable()
    {
        UiFixture fixture(configFile("notray"));
        QVERIFY(fixture.load());
        fixture.setTrayAvailable(false);
        QVERIFY(openSettings(fixture.window, QStringLiteral("general")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("closeToTrayBox"))) != nullptr);
        QVERIFY(!box->isEnabled());
        // The tool tip sits on the item around the switch.
        QQuickItem *row = itemNamed(settings, QStringLiteral("closeToTrayRow"));
        QVERIFY(row);
        QCOMPARE(row->property("hint").toString(), QStringLiteral("No system tray available"));

        // A click does nothing.
        click(settings, box);
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "closeToTray"));

        // The switch follows the tray.
        fixture.setTrayAvailable(true);
        QTRY_VERIFY(box->isEnabled());
        QVERIFY(row->property("hint").toString() != QStringLiteral("No system tray available"));
    }

    void thePlaybackCategoryChangesTheWriteInterval()
    {
        UiFixture fixture(configFile("interval"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("playback")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("queueWriteIntervalBox"))) != nullptr);
        QCOMPARE(Testing::prop<int>(fixture.playbackObject(), "queueWriteInterval"), 15);
        QCOMPARE(box->property("currentText").toString(), QStringLiteral("15 seconds"));

        // The list is 5, 10, 15, 30, 60.
        QVERIFY(QMetaObject::invokeMethod(box, "activated", Q_ARG(int, 3)));
        QCOMPARE(Testing::prop<int>(fixture.playbackObject(), "queueWriteInterval"), 30);
        QTRY_COMPARE(box->property("currentText").toString(), QStringLiteral("30 seconds"));

        Testing::setProp(fixture.scrobblerObject(), "privateMode", true);
        confirmReset(settings);
        QCOMPARE(Testing::prop<int>(fixture.playbackObject(), "queueWriteInterval"), 15);
        QVERIFY(!Testing::prop<bool>(fixture.scrobblerObject(), "privateMode"));
    }

    void theAudioCategoryGoesBackToItsDefaults()
    {
        UiFixture fixture(configFile("audioreset"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("audio")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *crossfadeBox = nullptr;
        QTRY_VERIFY(itemNamed(settings, QStringLiteral("replayGainModeBox")));
        QTRY_VERIFY((crossfadeBox = itemNamed(settings, QStringLiteral("crossfadeSpinBox"))) != nullptr);
        QCOMPARE(crossfadeBox->property("value").toInt(), 0);
        QCOMPARE(crossfadeBox->property("displayText").toString(), QStringLiteral("Off"));

        crossfadeBox->setProperty("value", 5);
        QVERIFY(QMetaObject::invokeMethod(crossfadeBox, "valueModified"));
        QCOMPARE(Testing::prop<int>(fixture.playbackObject(), "crossfadeSeconds"), 5);
        QTRY_COMPARE(crossfadeBox->property("displayText").toString(), QStringLiteral("5 seconds"));

        Testing::setProp(fixture.playbackObject(), "maxStreamBitRate", 192);
        Testing::setProp(fixture.replayGainObject(), "mode", 0);
        confirmReset(settings);
        QCOMPARE(Testing::prop<int>(fixture.playbackObject(), "maxStreamBitRate"), 0);
        QCOMPARE(Testing::prop<int>(fixture.playbackObject(), "crossfadeSeconds"), 0);
        // The mode Auto is the fourth value of the mode list (0 Off, 1 Track, 2 Album, 3 Auto).
        QCOMPARE(Testing::prop<int>(fixture.replayGainObject(), "mode"), 3);
        QTRY_COMPARE(crossfadeBox->property("value").toInt(), 0);
        QTRY_COMPARE(crossfadeBox->property("displayText").toString(), QStringLiteral("Off"));
    }

    void theLibraryCategoryShowsTheLastSyncAndSyncsAgain()
    {
        UiFixture fixture(configFile("library"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QTRY_VERIFY(Testing::prop<QDateTime>(fixture.sessionObject(), "lastSyncTime").isValid());
        QVERIFY(openSettings(fixture.window, QStringLiteral("library")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *label = nullptr;
        QQuickItem *button = nullptr;
        QTRY_VERIFY((label = itemNamed(settings, QStringLiteral("lastSyncLabel"))) != nullptr);
        QTRY_VERIFY((button = itemNamed(settings, QStringLiteral("syncNowButton"))) != nullptr);
        QVERIFY(!label->property("text").toString().isEmpty());
        QVERIFY(label->property("text").toString() != QLatin1String("Never"));
        QVERIFY(button->isEnabled());

        const int hits = fixture.server.hits(QStringLiteral("/rest/getArtists"));
        click(settings, button);
        QTRY_VERIFY_WITH_TIMEOUT(fixture.server.hits(QStringLiteral("/rest/getArtists")) > hits, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!Testing::prop<bool>(fixture.sessionObject(), "syncing"), 30'000);
        QTRY_VERIFY(button->isEnabled());
    }

    void theServerCategoryShowsTheProfile()
    {
        UiFixture fixture(configFile("server"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(openSettings(fixture.window, QStringLiteral("server")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        // The fake server uses plain HTTP, so the page shows the warning.
        QQuickItem *warning = nullptr;
        QTRY_VERIFY((warning = itemNamed(settings, QStringLiteral("plainHttpWarning"))) != nullptr);
        QVERIFY(warning->isVisible());
        // The page has no reset.
        QObject *page = currentPage(settings);
        QVERIFY(page);
        QVERIFY(!page->property("resettable").toBool());
    }

    void theGeneralCategorySwitchesTheDynamicTheme()
    {
        UiFixture fixture(configFile("dynamictheme"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("general")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *box = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("dynamicThemeBox"))) != nullptr);
        QVERIFY(!box->property("checked").toBool());
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "dynamicTheme"));

        click(settings, box);
        QVERIFY(Testing::prop<bool>(fixture.settingsObject(), "dynamicTheme"));
        QVERIFY(box->property("checked").toBool());

        // The reset sets the option back to off.
        confirmReset(settings);
        QVERIFY(!Testing::prop<bool>(fixture.settingsObject(), "dynamicTheme"));
        QTRY_VERIFY(!box->property("checked").toBool());
    }

    void theDiscordCategoryNeedsAnIdForTheSwitch()
    {
        UiFixture fixture(configFile("discord"));
        QVERIFY(fixture.load());
        // The category needs no server.
        QVERIFY(openSettings(fixture.window, QStringLiteral("discord")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QTRY_COMPARE(settings->property("currentCategory").toString(), QStringLiteral("discord"));
        QQuickItem *box = nullptr;
        QQuickItem *idField = nullptr;
        QTRY_VERIFY((box = itemNamed(settings, QStringLiteral("discordEnabledBox"))) != nullptr);
        QTRY_VERIFY((idField = itemNamed(settings, QStringLiteral("discordIdField"))) != nullptr);

        // Off by default, with no ID, and the switch is disabled.
        QVERIFY(!Testing::prop<bool>(fixture.discordObject(), "enabled"));
        QVERIFY(!box->isEnabled());
        QVERIFY(!box->property("checked").toBool());
        QVERIFY(idField->property("text").toString().isEmpty());
#if ARAEPLAY_UI_RUST
        QCOMPARE(Testing::prop<int>(fixture.discordObject(), "connectionState"), 0);
#else
        QCOMPARE(Testing::prop<int>(fixture.discordObject(), "connectionState"), static_cast<int>(DiscordClient::State::Stopped));
#endif

        // A wrong ID leaves the switch disabled. A valid ID enables it.
        idField->setProperty("text", QStringLiteral("12ab"));
        QVERIFY(QMetaObject::invokeMethod(idField, "editingFinished"));
        QVERIFY(!box->isEnabled());
        idField->setProperty("text", QStringLiteral("700000000000000001"));
        QVERIFY(QMetaObject::invokeMethod(idField, "editingFinished"));
        QTRY_VERIFY(box->isEnabled());
        QVERIFY(!Testing::prop<bool>(fixture.discordObject(), "enabled"));

        click(settings, box);
        QVERIFY(Testing::prop<bool>(fixture.discordObject(), "enabled"));
        QTRY_VERIFY(box->property("checked").toBool());
        QQuickItem *status = nullptr;
        QTRY_VERIFY((status = itemNamed(settings, QStringLiteral("discordStatusLabel"))) != nullptr);
        QTRY_COMPARE(status->property("text").toString(), QStringLiteral("Discord not found"));

        // A change of the ID to a wrong one switches the feature off again.
        idField->setProperty("text", QString());
        QVERIFY(QMetaObject::invokeMethod(idField, "editingFinished"));
        QVERIFY(!Testing::prop<bool>(fixture.discordObject(), "enabled"));
        QTRY_VERIFY(!box->isEnabled());
    }

    void theDiscordCategoryShowsPreviewsAndResetsTheTexts()
    {
        UiFixture fixture(configFile("discordtexts"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("discord")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *field = nullptr;
        QQuickItem *preview = nullptr;
        QQuickItem *statePreview = nullptr;
        QTRY_VERIFY((field = itemNamed(settings, QStringLiteral("playingDetailsField"))) != nullptr);
        QTRY_VERIFY((preview = itemNamed(settings, QStringLiteral("playingPreviewCardDetails"))) != nullptr);
        QTRY_VERIFY((statePreview = itemNamed(settings, QStringLiteral("playingPreviewCardState"))) != nullptr);
        // No server and no song: the card shows the template.
        QCOMPARE(preview->property("text").toString(), QStringLiteral("{title}"));

        Testing::setProp(fixture.discordObject(), "playingDetails", QStringLiteral("{title} / {nope}"));
        QTRY_COMPARE(preview->property("text").toString(), QStringLiteral("{title} / {nope}"));
        QTRY_COMPARE(field->property("text").toString(), QStringLiteral("{title} / {nope}"));
        Testing::setProp(fixture.discordObject(), "playingState", QStringLiteral("   "));
        QTRY_VERIFY(!statePreview->isVisible());

        // The ID stays when the page goes back to its defaults.
        Testing::setProp(fixture.discordObject(), "applicationId", QStringLiteral("700000000000000001"));
        confirmReset(settings);
        QCOMPARE(Testing::prop<QString>(fixture.discordObject(), "playingDetails"), QStringLiteral("{title}"));
        QCOMPARE(Testing::prop<QString>(fixture.discordObject(), "playingState"), QStringLiteral("{artist}"));
        QCOMPARE(Testing::prop<QString>(fixture.discordObject(), "applicationId"), QStringLiteral("700000000000000001"));
        QTRY_COMPARE(field->property("text").toString(), QStringLiteral("{title}"));
    }

    void thePreviewCardsShowTheSongsOfTheUser()
    {
        UiFixture fixture(configFile("discordsongs"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(openSettings(fixture.window, QStringLiteral("discord")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *playing = nullptr;
        QQuickItem *paused = nullptr;
        QTRY_VERIFY((playing = itemNamed(settings, QStringLiteral("playingPreviewCardDetails"))) != nullptr);
        QTRY_VERIFY((paused = itemNamed(settings, QStringLiteral("pausedPreviewCardState"))) != nullptr);
        Testing::setProp(fixture.discordObject(), "playingDetails", QStringLiteral("{title}"));
        Testing::setProp(fixture.discordObject(), "pausedState", QStringLiteral("Paused · {artist}"));

        // Nothing plays: the first song of the library.
        QTRY_COMPARE(playing->property("text").toString(), QStringLiteral("Song 0000-0-00"));
        QCOMPARE(paused->property("text").toString(), QStringLiteral("Paused · Artist 0000"));

        // A song plays: both cards use it.
        Testing::invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 2);
        QTRY_COMPARE(playing->property("text").toString(), QStringLiteral("Song 0000-0-02"));
        QCOMPARE(paused->property("text").toString(), QStringLiteral("Paused · Artist 0000"));

        // The song changes: the cards change.
        Testing::invoke(fixture.playbackObject(), "play", QVariantMap{{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 3);
        QTRY_COMPARE(playing->property("text").toString(), QStringLiteral("Song 0000-0-03"));

        // The song is paused: the cards keep it.
        Testing::invoke(fixture.controllerObject(), "pause");
        QCOMPARE(playing->property("text").toString(), QStringLiteral("Song 0000-0-03"));
    }

    void thePreviewCardsShowThePlaceholdersForAnEmptyLibrary()
    {
        UiFixture fixture(configFile("discordempty"), 0, 0, 0);
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(openSettings(fixture.window, QStringLiteral("discord")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QQuickItem *playing = nullptr;
        QTRY_VERIFY((playing = itemNamed(settings, QStringLiteral("playingPreviewCardDetails"))) != nullptr);
        QCOMPARE(playing->property("text").toString(), QStringLiteral("{title}"));
    }

    void theDiscordLabelsAlignWithTheirBoxesAndEachSectionHasOneCard()
    {
        UiFixture fixture(configFile("discordalign"));
        QVERIFY(fixture.load());
        QVERIFY(openSettings(fixture.window, QStringLiteral("discord")));
        QQuickWindow *settings = settingsWindow(fixture.window);
        QTRY_VERIFY(itemNamed(settings, QStringLiteral("pausedSmallField")) != nullptr);

        struct Row {
            const char *box;
            const char *label;
        };
        const Row rows[] = {
            {"discordIdField", "Application ID:"},
            {"discordLargeKeyField", "Large image key:"},
            {"discordSmallKeyField", "Small image key:"},
            {"playingDetailsField", "First line:"},
            {"playingStateField", "Second line:"},
            {"playingLargeField", "Large image text:"},
            {"pausedDetailsField", "First line:"},
            {"pausedStateField", "Second line:"},
            {"pausedLargeField", "Large image text:"},
            {"pausedSmallField", "Small image text:"},
            {"discordTimerBox", "Timer:"},
            {"discordTimerModeBox", "Time shown:"},
            {"discordStatusDisplayBox", "Status text:"},
        };
        const auto items = itemsBelow(settings->contentItem());
        for (const Row &row : rows) {
            QQuickItem *box = itemNamed(settings, QString::fromLatin1(row.box));
            QVERIFY2(box, row.box);
            // The label of the form that is nearest to the box on the same line.
            QQuickItem *label = nullptr;
            qreal best = 1e9;
            const qreal boxCentre = box->mapToScene(QPointF(0, box->height() / 2)).y();
            for (QQuickItem *item : items) {
                if (item->isVisible() && item->property("text").toString() == QString::fromLatin1(row.label)) {
                    const qreal distance = std::abs(item->mapToScene(QPointF(0, item->height() / 2)).y() - boxCentre);
                    if (distance < best) {
                        best = distance;
                        label = item;
                    }
                }
            }
            QVERIFY2(label, row.label);
            QVERIFY2(best <= 1.0, qPrintable(QStringLiteral("%1: %2").arg(QString::fromLatin1(row.label)).arg(best)));
        }

        int cards = 0;
        for (QQuickItem *item : items) {
            if (item->objectName().endsWith(QLatin1String("PreviewCard"))) {
                ++cards;
            }
        }
        QCOMPARE(cards, 2);
        QVERIFY(itemNamed(settings, QStringLiteral("playingDetailsPreview")) == nullptr);
        QVERIFY(itemNamed(settings, QStringLiteral("discordPlaceholderHint")) == nullptr);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiSettings test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uisettings.moc"
