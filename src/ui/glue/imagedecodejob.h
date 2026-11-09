// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QImage>
#include <QObject>
#include <QRunnable>
#include <QString>

namespace Araeplay
{
/// Decodes an image on a thread of the global thread pool, so that the main thread does not decode it.
/// Connect decoded() to the receiver with a queued connection before start(). A queued connection stays valid when the receiver
/// ends before the job: the result is dropped. The job deletes itself.
class ImageDecodeJob : public QObject, public QRunnable
{
    Q_OBJECT

public:
    /// "side" greater than 0 scales the image down to fit a square of this size, with smooth scaling. 0 keeps the size.
    explicit ImageDecodeJob(QByteArray data, int side = 0, QObject *parent = nullptr);

    /// A job that reads the image from a file on the thread of the pool. A file that cannot be read gives a null image.
    static ImageDecodeJob *fromFile(const QString &path, int side = 0, QObject *parent = nullptr);

    /// Give the job to the global thread pool.
    void start();

    void run() override;

Q_SIGNALS:
    /// The decoded image. It is a null image when the data is not an image.
    void decoded(const QImage &image);

private:
    QByteArray m_data;
    QString m_path; ///< When it is not empty, the job reads this file and not "m_data".
    int m_side;
};
} // namespace Araeplay
