// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/imagedecodejob.h"

#include <QImageReader>
#include <QThreadPool>

namespace Araeplay
{
ImageDecodeJob::ImageDecodeJob(QByteArray data, int side, QObject *parent)
    : QObject(parent)
    , m_data(std::move(data))
    , m_side(side)
{
    // The job is a QObject of the main thread. It ends with deleteLater() in that thread, after the signal went out.
    setAutoDelete(false);
}

ImageDecodeJob *ImageDecodeJob::fromFile(const QString &path, int side, QObject *parent)
{
    auto *job = new ImageDecodeJob(QByteArray(), side, parent);
    job->m_path = path;
    return job;
}

void ImageDecodeJob::start()
{
    QThreadPool::globalInstance()->start(this);
}

void ImageDecodeJob::run()
{
    QImage image = m_path.isEmpty() ? QImage::fromData(m_data) : QImageReader(m_path).read();
    if (m_side > 0 && !image.isNull()) {
        image = image.scaled(m_side, m_side, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    m_data.clear();
    Q_EMIT decoded(image);
    deleteLater();
}
} // namespace Araeplay
