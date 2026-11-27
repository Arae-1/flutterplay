// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The image provider of the covers, "image://cover/<cover art id>", for the Rust application. Qt cannot take a Rust class as an async
// image provider (cxx-qt supports QObject bases only), so this thin shim holds the provider. It has no rules: the core decides where
// a cover comes from (rust/crates/flutterplay-desktop/src/cover.rs). The shim decodes the image with QImage and scales an offline file
// down to the requested size.
#include <QQuickAsyncImageProvider>

namespace Flutterplay
{
/// Gives cover art to QML Image items. The id must be percent encoded. The requested size selects the size that the server scales to.
/// The sizes are rounded up to 64, 128, 256, 512, or 1024 pixels, so that the cache has few files for each image.
class CoverArtProvider : public QQuickAsyncImageProvider
{
public:
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override;

    /// The size that the provider asks for a requested size.
    static int bucketFor(const QSize &requestedSize);
};
} // namespace Flutterplay
