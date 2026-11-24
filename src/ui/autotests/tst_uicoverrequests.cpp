// SPDX-License-Identifier: GPL-3.0-or-later
// A cover image is requested once for each size that the layout needs. A change of the layout must not
// request the images again: each request costs a file read and an image decode on the main thread.
#include "uifixture.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QIcon>
#include <QMutex>
#include <QMutexLocker>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using Testing::EnumArg;
using Testing::child;
using Testing::invoke;
using Testing::prop;
using Testing::setProp;

namespace
{
#if ARAEPLAY_UI_RUST
using CoverProviderBase = CoverArtProvider; // The shim of the Rust window (ui/shim/coverprovider.h).
#else
using CoverProviderBase = CoverArtImageProvider;
#endif

/// Counts the requests and gives them to the real provider.
class CountingProvider : public CoverProviderBase
{
public:
#if ARAEPLAY_UI_RUST
    CountingProvider() = default;
#else
    explicit CountingProvider(Session *session)
        : CoverProviderBase(session)
    {
    }
#endif

    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override
    {
        {
            const QMutexLocker locker(&m_mutex);
            m_requests.append({id, requestedSize});
        }
        return CoverProviderBase::requestImageResponse(id, requestedSize);
    }

    QList<QPair<QString, QSize>> requests() const
    {
        const QMutexLocker locker(&m_mutex);
        return m_requests;
    }

private:
    mutable QMutex m_mutex;
    QList<QPair<QString, QSize>> m_requests;
};

QQuickItem *itemNamed(QQuickItem *root, const QString &name)
{
    const auto children = root->childItems();
    for (QQuickItem *child : children) {
        if (child->objectName() == name) {
            return child;
        }
        if (QQuickItem *found = itemNamed(child, name)) {
            return found;
        }
    }
    return nullptr;
}

/// All items below "root" with an object name.
QList<QQuickItem *> itemsNamed(QQuickItem *root, const QString &name)
{
    QList<QQuickItem *> found;
    const auto children = root->childItems();
    for (QQuickItem *child : children) {
        if (child->objectName() == name) {
            found.append(child);
        }
        found.append(itemsNamed(child, name));
    }
    return found;
}

/// The artist image of the artist with this name, in a list or in a header. Null when there is none.
QQuickItem *artistImageOf(QQuickItem *root, const QString &artistName)
{
    for (QQuickItem *image : itemsNamed(root, QStringLiteral("artistImage"))) {
        if (image->property("artistName").toString() == artistName) {
            return image;
        }
    }
    return nullptr;
}

/// The text of the placeholder of an image. Empty when the placeholder has no text or is hidden.
QString placeholderText(QQuickItem *image)
{
    const auto labels = itemsNamed(image, QStringLiteral("fallbackText"));
    return !labels.isEmpty() && labels.constFirst()->isVisible() ? labels.constFirst()->property("text").toString() : QString();
}

/// The requests of the provider for images of artists.
int artistRequests(const QList<QPair<QString, QSize>> &requests)
{
    int count = 0;
    for (const auto &request : requests) {
        count += request.first.startsWith(QLatin1String("ar-")) ? 1 : 0;
    }
    return count;
}

/// A counting provider for the window of the fixture. The C++ provider needs the session of the fixture.
CountingProvider *newCountingProvider(UiFixture &fixture)
{
#if ARAEPLAY_UI_RUST
    return new CountingProvider;
#else
    return new CountingProvider(&fixture.cppOnlySession());
#endif
}
} // namespace

class TestUiCoverRequests : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    /// The rows of the model of the pins. The model is an item model for QML.
    static int pinRows(QObject *controller)
    {
        return qobject_cast<QAbstractItemModel *>(child(controller, "pins"))->rowCount();
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void layoutChangesDoNotRequestAgain()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc")));
        auto *provider = newCountingProvider(fixture);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        QQuickWindow *window = fixture.window;
        window->resize(1000, 700);
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QTest::qWait(800);

        // The first layout asks once for each cover, with a size that is a power of two between 64 and 1024.
        const auto first = provider->requests();
        QVERIFY(!first.isEmpty());
        QSet<QString> distinct;
        for (const auto &request : first) {
            const int side = request.second.width();
            QCOMPARE(request.second.height(), side);
            QVERIFY2(side >= 64 && side <= 1024 && (side & (side - 1)) == 0, qPrintable(QString::number(side)));
            distinct.insert(request.first);
        }
        QCOMPARE(first.size(), int(distinct.size()));

        // The window changes its size, and the side panel opens and closes. The covers stay at the same size.
        for (const int width : {900, 1200, 1100, 1400}) {
            window->resize(width, 700);
            QTest::qWait(150);
        }
        setProp(fixture.settingsObject(), "sidePanelVisible", true);
        QTest::qWait(500);
        setProp(fixture.settingsObject(), "sidePanelVisible", false);
        QTest::qWait(500);
        QCOMPARE(provider->requests().size(), first.size());
    }

    /// The setting is off by default. Then the list of artists shows the initials and sends no request for an image.
    void artistImagesAreNotRequestedWhileTheSettingIsOff()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc-artists-off")));
        auto *provider = newCountingProvider(fixture);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        QVERIFY(!prop<bool>(fixture.settingsObject(), "artistImages"));
        fixture.window->resize(1000, 700);
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("ArtistsPage"))));

        QQuickItem *image = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((image = artistImageOf(fixture.window->contentItem(), QStringLiteral("Artist 0001"))) != nullptr, 15'000);
        QTRY_COMPARE(placeholderText(image), QStringLiteral("A0"));
        QTest::qWait(800);
        QCOMPARE(artistRequests(provider->requests()), 0);
        QVERIFY(!image->property("imageReady").toBool());
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getCoverArt")), 0);
    }

    /// With the setting on, the list loads the image of an artist from the server. An artist without an image keeps the initials.
    void artistImagesAreShownWhileTheSettingIsOn()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc-artists-on")));
        fixture.server.artistsWithoutImage.insert(2);
        auto *provider = newCountingProvider(fixture);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        setProp(fixture.settingsObject(), "artistImages", true);
        fixture.window->resize(1000, 700);
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "openPage", Q_ARG(QString, QStringLiteral("ArtistsPage"))));

        QQuickItem *withImage = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((withImage = artistImageOf(fixture.window->contentItem(), QStringLiteral("Artist 0001"))) != nullptr, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(withImage->property("imageReady").toBool(), 15'000);
        QVERIFY(placeholderText(withImage).isEmpty());
        QQuickItem *withoutImage = nullptr;
        QTRY_VERIFY((withoutImage = artistImageOf(fixture.window->contentItem(), QStringLiteral("Artist 0002"))) != nullptr);
        QCOMPARE(placeholderText(withoutImage), QStringLiteral("A0"));
        QVERIFY(!withoutImage->property("imageReady").toBool());

        // The artist with no image causes no request: five of six artists have an image.
        QTRY_COMPARE_WITH_TIMEOUT(artistRequests(provider->requests()), 5, 15'000);
        QTest::qWait(500);
        QCOMPARE(artistRequests(provider->requests()), 5);
        QVERIFY(provider->requests().contains(qMakePair(QStringLiteral("ar-ar1"), QSize(64, 64))) || provider->requests().contains(qMakePair(QStringLiteral("ar-ar1"), QSize(128, 128))));

        // The setting turns the images off again: the next page of artist items has the initials, and the server gets no new request.
        const int before = fixture.server.hits(QStringLiteral("/rest/getCoverArt"));
        setProp(fixture.settingsObject(), "artistImages", false);
        QTRY_VERIFY(!withImage->property("imageReady").toBool());
        QCOMPARE(placeholderText(withImage), QStringLiteral("A0"));
        QCOMPARE(fixture.server.hits(QStringLiteral("/rest/getCoverArt")), before);
    }

    /// The page of an artist shows the image in its head when the setting is on, and the initials when it is off.
    void theArtistPageShowsTheImageInItsHead()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc-artist-page")));
        auto *provider = newCountingProvider(fixture);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        fixture.window->resize(1000, 700);
        const QVariant properties = QVariantMap{{QStringLiteral("artistId"), QStringLiteral("ar3")}, {QStringLiteral("title"), QStringLiteral("Artist 0003")}};
        QVERIFY(QMetaObject::invokeMethod(fixture.window, "pushPage", Q_ARG(QString, QStringLiteral("AlbumsPage")), Q_ARG(QVariant, properties)));
        QQuickItem *head = nullptr;
        QTRY_VERIFY_WITH_TIMEOUT((head = artistImageOf(fixture.window->contentItem(), QStringLiteral("Artist 0003"))) != nullptr, 15'000);
        QTRY_COMPARE(placeholderText(head), QStringLiteral("A0"));
        QTest::qWait(500);
        QCOMPARE(artistRequests(provider->requests()), 0);

        setProp(fixture.settingsObject(), "artistImages", true);
        QTRY_VERIFY_WITH_TIMEOUT(head->property("imageReady").toBool(), 15'000);
        QVERIFY(placeholderText(head).isEmpty());
        QCOMPARE(head->property("coverArtId").toString(), QStringLiteral("ar-ar3"));
        QCOMPARE(artistRequests(provider->requests()), 1);
    }

    /// The popup of the downloads asks for covers only while it is open. A closed popup makes no request.
    void theClosedOfflinePopupRequestsNoCover()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc-popup")));
        fixture.server.serveSongFiles = true;
        fixture.setFreeSpaceBytes(100LL * 1024 * 1024 * 1024);
        auto *provider = newCountingProvider(fixture);
        QVERIFY(fixture.load(provider));
        QVERIFY(fixture.connectToServer());
        QObject *controller = fixture.offlineControllerObject();
        invoke(controller, "confirmFolder", fixture.data.filePath(QStringLiteral("offline-files")));
        QTRY_VERIFY(prop<bool>(controller, "storageChosen"));
        QQuickWindow *window = fixture.window;
        window->resize(1000, 700);
        QVERIFY(QMetaObject::invokeMethod(window, "openPage", Q_ARG(QString, QStringLiteral("AlbumsPage"))));
        QTest::qWait(800);

        // Pins change while the popup is closed. The pins model has rows, but no cover is requested for them.
        const QString album = QStringLiteral("al0-0");
#if ARAEPLAY_UI_RUST
        invoke(controller, "setPinned", EnumArg{offlineKindTypeName, OfflineControllerEnums::Album}, album, album, true);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(controller, "hasPins") && prop<int>(controller, "waitingCount") == 0, 30'000);
        QTRY_COMPARE(pinRows(controller), 1);
        QTest::qWait(800);
        const auto closed = provider->requests();
        invoke(controller, "setPinned", EnumArg{offlineKindTypeName, OfflineControllerEnums::Playlist}, QStringLiteral("p1"), QStringLiteral("p1"), true);
#else
        invoke(controller, "setPinned", EnumArg{offlineKindTypeName, OfflineController::Album}, album, album, true);
        QTRY_VERIFY_WITH_TIMEOUT(prop<bool>(controller, "hasPins") && prop<int>(controller, "waitingCount") == 0, 30'000);
        QTRY_COMPARE(pinRows(controller), 1);
        QTest::qWait(800);
        const auto closed = provider->requests();
        invoke(controller, "setPinned", EnumArg{offlineKindTypeName, OfflineController::Playlist}, QStringLiteral("p1"), QStringLiteral("p1"), true);
#endif
        QTRY_COMPARE_WITH_TIMEOUT(pinRows(controller), 2, 30'000);
        QTRY_VERIFY_WITH_TIMEOUT(prop<int>(controller, "waitingCount") == 0, 30'000);
        QTest::qWait(800);
        // The playlist and the new covers of the album pins are not requested by the closed popup.
        QCOMPARE(provider->requests().size(), closed.size());

        // An open popup asks for the covers of its rows.
        QQuickItem *button = itemNamed(window->contentItem(), QStringLiteral("offlineButton"));
        QVERIFY(button);
        QVERIFY(QMetaObject::invokeMethod(button, "clicked"));
        QObject *popup = button->findChild<QObject *>(QStringLiteral("offlinePopup"));
        QVERIFY(popup);
        QTRY_VERIFY(popup->property("visible").toBool());
        QTRY_VERIFY_WITH_TIMEOUT(provider->requests().size() > closed.size(), 10'000);
    }
};

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestUiCoverRequests test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_uicoverrequests.moc"
