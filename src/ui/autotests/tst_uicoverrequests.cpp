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
#include <QQuickStyle>
#include <QTest>

#include <clocale>

using namespace Araeplay;

namespace
{
/// Counts the requests and gives them to the real provider.
class CountingProvider : public CoverArtImageProvider
{
public:
    using CoverArtImageProvider::CoverArtImageProvider;

    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override
    {
        {
            const QMutexLocker locker(&m_mutex);
            m_requests.append({id, requestedSize});
        }
        return CoverArtImageProvider::requestImageResponse(id, requestedSize);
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
} // namespace

class TestUiCoverRequests : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QIcon::setThemeName(QStringLiteral("breeze"));
    }

    void layoutChangesDoNotRequestAgain()
    {
        UiFixture fixture(m_config.filePath(QStringLiteral("araeplayrc")));
        auto *provider = new CountingProvider(&fixture.session);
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
        fixture.settings.setSidePanelVisible(true);
        QTest::qWait(500);
        fixture.settings.setSidePanelVisible(false);
        QTest::qWait(500);
        QCOMPARE(provider->requests().size(), first.size());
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
