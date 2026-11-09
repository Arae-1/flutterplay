// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinelocalfiles.h"

#include <QSet>

namespace Araeplay
{
OfflineLocalFiles::OfflineLocalFiles(QObject *parent)
    : QObject(parent)
{
}

void OfflineLocalFiles::rebuild(QStringList *changedIds)
{
    QHash<QString, QString> paths;
    if (hasStorage()) {
        for (auto it = m_relative.cbegin(); it != m_relative.cend(); ++it) {
            const QString path = m_storage.absolutePath(it.value());
            if (!path.isEmpty()) {
                paths.insert(it.key(), path);
            }
        }
    }
    QSet<QString> ids;
    for (auto it = paths.cbegin(); it != paths.cend(); ++it) {
        if (m_paths.value(it.key()) != it.value()) {
            ids.insert(it.key());
        }
    }
    for (auto it = m_paths.cbegin(); it != m_paths.cend(); ++it) {
        if (!paths.contains(it.key())) {
            ids.insert(it.key());
        }
    }
    m_paths = std::move(paths);
    *changedIds = QStringList(ids.begin(), ids.end());
}

void OfflineLocalFiles::setStorage(const QString &root, const QString &profileId)
{
    m_storage = OfflineStorage(root, profileId);
    QStringList ids;
    rebuild(&ids);
    if (!ids.isEmpty()) {
        Q_EMIT changed(ids);
    }
}

void OfflineLocalFiles::setFiles(const QHash<QString, QString> &relativePaths)
{
    m_relative = relativePaths;
    QStringList ids;
    rebuild(&ids);
    if (!ids.isEmpty()) {
        Q_EMIT changed(ids);
    }
}

void OfflineLocalFiles::remove(const QString &songId)
{
    const bool had = m_paths.remove(songId) > 0;
    m_relative.remove(songId);
    if (had) {
        Q_EMIT changed({songId});
    }
}

QString OfflineLocalFiles::songPath(const QString &songId) const
{
    return m_paths.value(songId);
}

QString OfflineLocalFiles::coverPath(const QString &coverArtId) const
{
    if (!hasStorage() || coverArtId.isEmpty()) {
        return {};
    }
    return m_storage.absolutePath(OfflineStorage::relativeCoverPath(coverArtId));
}
} // namespace Araeplay
