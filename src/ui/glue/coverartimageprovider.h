// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QQuickAsyncImageProvider>

namespace Araeplay
{
class Session;

/// Gives cover art to QML Image items. The source is "image://cover/<cover art id>".
/// The id must be percent encoded. The requested size (sourceSize) selects the size that the server scales to.
/// The sizes are rounded up to 64, 128, 256, 512, or 1024 pixels, so that the cache has few files for each image.
///
/// Order of the sources: the offline cover file of the cover cache (CoverArtCache::setOfflineCovers(); one file of 512 pixels for each
/// cover, for all sizes; the image is scaled down for a smaller size), then the cover cache, then the server. A cover that the offline
/// cache has causes no request to the server.
class CoverArtImageProvider : public QQuickAsyncImageProvider
{
public:
    explicit CoverArtImageProvider(Session *session);

    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override;

    /// The size that the provider asks from the server for a requested size.
    static int bucketFor(const QSize &requestedSize);

private:
    Session *m_session;
};
} // namespace Araeplay
