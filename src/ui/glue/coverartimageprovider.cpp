// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/coverartimageprovider.h"

#include "ui/glue/session.h"

#include <QImage>
#include <QQuickImageResponse>
#include <QQuickTextureFactory>

namespace Araeplay
{
namespace
{
class CoverArtResponse : public QQuickImageResponse
{
public:
    CoverArtResponse(Session *session, const QString &id, int size)
    {
        CoverArtCache *cache = session->coverArtCache();
        if (!cache || id.isEmpty()) {
            finish(QImage());
            return;
        }
        cache->request(id, size, this, [this](ApiResult<QByteArray> result) {
            finish(result.ok() ? QImage::fromData(result.value()) : QImage());
        });
    }

    QQuickTextureFactory *textureFactory() const override
    {
        return QQuickTextureFactory::textureFactoryForImage(m_image);
    }

private:
    void finish(const QImage &image)
    {
        m_image = image;
        // Qt Quick reads the image after the signal. An empty image shows the error status of the Image item.
        QMetaObject::invokeMethod(this, &QQuickImageResponse::finished, Qt::QueuedConnection);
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
