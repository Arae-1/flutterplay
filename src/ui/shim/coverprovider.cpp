// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/coverprovider.h"

#include "flutterplay_desktop/src/cover.cxx.h"

#include <cstdint>

#include <QImage>
#include <QImageReader>
#include <QPointer>
#include <QQuickImageResponse>
#include <QQuickTextureFactory>
#include <QRunnable>
#include <QThreadPool>

namespace Flutterplay
{
namespace
{
/// The size of the offline cover files. A smaller request is made from the file.
constexpr int kOfflineCoverSize = 512;

/// The response of one request. The image is made on a thread of the pool and handed to the thread of the response.
class CoverArtResponse : public QQuickImageResponse
{
public:
    CoverArtResponse(const QString &id, int size)
    {
        QPointer<CoverArtResponse> self(this);
        QThreadPool::globalInstance()->start(QRunnable::create([self, id, size]() {
            if (!self) {
                return;
            }
            const QImage image = load(id, size);
            if (!self) {
                return;
            }
            QMetaObject::invokeMethod(
                self.data(),
                [self, image]() {
                    if (self) {
                        self->finish(image);
                    }
                },
                Qt::QueuedConnection);
        }));
    }

    QQuickTextureFactory *textureFactory() const override
    {
        return QQuickTextureFactory::textureFactoryForImage(m_image);
    }

private:
    /// The offline file comes first. A file that is no image gives the cover of the core without the file. A smaller size is scaled
    /// from the offline file. An empty image shows the error status of the Image item.
    static QImage load(const QString &id, int size)
    {
        const QByteArray utf8 = id.toUtf8();
        const QString path = fromRust(Flutterplay::Cover::cover_offline_path(rust::Str(utf8.constData(), size_t(utf8.size()))));
        if (!path.isEmpty()) {
            QImage image = QImageReader(path).read();
            if (!image.isNull()) {
                if (size < kOfflineCoverSize) {
                    image = image.scaled(size, size, Qt::KeepAspectRatio, Qt::SmoothTransformation);
                }
                return image;
            }
            return decode(id, size, false);
        }
        return decode(id, size, true);
    }

    /// The image of the core. The bytes come as the core sends them; the image is decoded as they are.
    static QImage decode(const QString &id, int size, bool useOfflineFile)
    {
        const QByteArray utf8 = id.toUtf8();
        const rust::Vec<uint8_t> bytes = Flutterplay::Cover::cover_art_bytes(rust::Str(utf8.constData(), size_t(utf8.size())), size, useOfflineFile);
        if (bytes.empty()) {
            return QImage();
        }
        return QImage::fromData(bytes.data(), int(bytes.size()));
    }

    static QString fromRust(const rust::String &text)
    {
        return QString::fromUtf8(text.data(), qsizetype(text.size()));
    }

    void finish(const QImage &image)
    {
        m_image = image;
        Q_EMIT finished();
    }

    QImage m_image;
};
} // namespace

int CoverArtProvider::bucketFor(const QSize &requestedSize)
{
    const int wanted = qMax(requestedSize.width(), requestedSize.height());
    for (const int bucket : {64, 128, 256, 512}) {
        if (wanted <= bucket) {
            return bucket;
        }
    }
    return 1024;
}

QQuickImageResponse *CoverArtProvider::requestImageResponse(const QString &id, const QSize &requestedSize)
{
    return new CoverArtResponse(id, bucketFor(requestedSize));
}
} // namespace Flutterplay
