// SPDX-License-Identifier: GPL-3.0-or-later
// The test of the image provider shim for "image://cover/" (src/ui/shim/coverprovider.{h,cpp}). The core runs as in the application: the
// Rust Backend connects to the fake server, and the requests go through the Rust function cover_art_bytes. The fake server only.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "ui/shim/coverprovider.h"

#include <KLocalizedString>

#include <QBuffer>
#include <QImage>
#include <QQuickImageResponse>
#include <QQuickTextureFactory>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

class TestCoverProviderRs : public QObject
{
    Q_OBJECT

private:
    std::unique_ptr<QTemporaryDir> m_data;
    std::unique_ptr<QTemporaryDir> m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    std::unique_ptr<Backend> m_session;

    /// The answer of one request: the finished signal, then the size of the texture (empty when the image is empty).
    static void requestSize(CoverArtProvider &provider, const QString &id, QSize &size)
    {
        QQuickImageResponse *response = provider.requestImageResponse(id, QSize(128, 128));
        QSignalSpy finished(response, &QQuickImageResponse::finished);
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 1, 10'000);
        if (QQuickTextureFactory *factory = response->textureFactory()) {
            size = factory->textureSize();
            delete factory;
        }
        response->deleteLater();
    }

    static QByteArray pngOf(const QSize &size)
    {
        QImage image(size, QImage::Format_RGB32);
        image.fill(Qt::red);
        QByteArray bytes;
        QBuffer buffer(&bytes);
        buffer.open(QIODevice::WriteOnly);
        image.save(&buffer, "PNG");
        return bytes;
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        m_data = std::make_unique<QTemporaryDir>();
        m_cache = std::make_unique<QTemporaryDir>();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        m_session.reset();
        stop_test_app();
    }

    void aRequestSizeRoundsUpToTheSizesOfTheCache()
    {
        QCOMPARE(CoverArtProvider::bucketFor(QSize(1, 1)), 64);
        QCOMPARE(CoverArtProvider::bucketFor(QSize(64, 10)), 64);
        QCOMPARE(CoverArtProvider::bucketFor(QSize(65, 1)), 128);
        QCOMPARE(CoverArtProvider::bucketFor(QSize(300, 300)), 512);
        QCOMPARE(CoverArtProvider::bucketFor(QSize(513, 1)), 1024);
        QCOMPARE(CoverArtProvider::bucketFor(QSize(5000, 1)), 1024);
    }

    void aCoverOfTheServerGivesAnImageOfItsOwnSize()
    {
        FakeNavidrome server(2, 1, 1);
        QVERIFY(server.start());
        server.coverImages.insert(QStringLiteral("cov1"), pngOf(QSize(200, 100)));
        stop_test_app();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        m_session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        m_session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), Backend::BackendState::Ready, 15'000);

        CoverArtProvider provider;
        // A cache image is not scaled: the image has its size on the server.
        QSize size;
        requestSize(provider, QStringLiteral("cov1"), size);
        QCOMPARE(size, QSize(200, 100));
    }

    void anUnknownCoverGivesNoImage()
    {
        CoverArtProvider provider;
        QSize size;
        requestSize(provider, QStringLiteral("nothing"), size);
        QCOMPARE(size, QSize());
    }
};

QTEST_MAIN(TestCoverProviderRs)
#include "tst_coverprovider.moc"
