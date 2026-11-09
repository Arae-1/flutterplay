// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/coverartimageprovider.h"

#include "core/offline/offlinedownloader.h"
#include "ui/glue/imagedecodejob.h"
#include "ui/glue/session.h"

#include <QImage>
#include <QPointer>
#include <QQuickImageResponse>
#include <QQuickTextureFactory>

namespace Araeplay
{
namespace
{
/// The size of the offline cover files.
constexpr int kOfflineCoverSize = OfflineDownloader::kCoverSize;

class CoverArtResponse : public QQuickImageResponse
{
public:
    CoverArtResponse(Session *session, const QString &id, int size)
    {
        // Qt Quick calls the provider on a thread of its own. The network access manager
        // belongs to the main thread, so the request goes there.
        QPointer<CoverArtResponse> self(this);
        QMetaObject::invokeMethod(
            session,
            [self, session, id, size]() {
                if (!self) {
                    return;
                }
                const CoverArtCache *cache = session->coverArtCache();
                const QString path = cache ? cache->offlineFile(id) : QString();
                if (!path.isEmpty()) {
                    self->fromFile(session, path, id, size);
                    return;
                }
                self->fromCache(session, id, size);
            },
            Qt::QueuedConnection);
    }

    QQuickTextureFactory *textureFactory() const override
    {
        return QQuickTextureFactory::textureFactoryForImage(m_image);
    }

private:
    /// The offline file has the cover at the size 512. A smaller size is made from it. A file that is not an image gives the other sources.
    void fromFile(Session *session, const QString &path, const QString &id, int size)
    {
        QPointer<CoverArtResponse> self(this);
        auto *job = ImageDecodeJob::fromFile(path, size < kOfflineCoverSize ? size : 0);
        QObject::connect(
            job,
            &ImageDecodeJob::decoded,
            this,
            [self, session, id, size](const QImage &image) {
                if (!self) {
                    return;
                }
                if (image.isNull()) {
                    self->fromCache(session, id, size, false);
                } else {
                    self->finish(image);
                }
            },
            Qt::QueuedConnection);
        job->start();
    }

    void fromCache(Session *session, const QString &id, int size, bool useOfflineFile = true)
    {
        QPointer<CoverArtResponse> self(this);
        CoverArtCache *cache = session->coverArtCache();
        if (!cache || id.isEmpty()) {
            finish(QImage());
            return;
        }
        cache->request(id, size, this, [self](ApiResult<QByteArray> result) {
            if (!self) {
                return;
            }
            if (!result.ok()) {
                self->finish(QImage());
                return;
            }
            // The decoding of a large cover takes long on a slow machine. It runs on a thread of the pool, and the result
            // goes to the thread of the response.
            auto *job = new ImageDecodeJob(result.value());
            QObject::connect(
                job,
                &ImageDecodeJob::decoded,
                self.data(),
                [self](const QImage &image) {
                    if (self) {
                        self->finish(image);
                    }
                },
                Qt::QueuedConnection);
            job->start();
        },
        useOfflineFile);
    }

    void finish(const QImage &image)
    {
        // Qt Quick reads the image after the signal. An empty image shows the error status of the Image item.
        m_image = image;
        Q_EMIT finished();
    }

    QImage m_image;
};
} // namespace

CoverArtImageProvider::CoverArtImageProvider(Session *session)
    : m_session(session)
{
}

int CoverArtImageProvider::bucketFor(const QSize &requestedSize)
{
    const int wanted = qMax(requestedSize.width(), requestedSize.height());
    for (const int bucket : {64, 128, 256, 512}) {
        if (wanted <= bucket) {
            return bucket;
        }
    }
    return 1024;
}

QQuickImageResponse *CoverArtImageProvider::requestImageResponse(const QString &id, const QSize &requestedSize)
{
    return new CoverArtResponse(m_session, id, bucketFor(requestedSize));
}
} // namespace Araeplay
