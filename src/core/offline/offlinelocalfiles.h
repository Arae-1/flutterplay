// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/offline/offlinestorage.h"

#include <QHash>
#include <QObject>
#include <QString>
#include <QStringList>

namespace Araeplay
{
/// The local files of the offline cache, in memory: for each song with a complete file, the absolute path of the file.
///
/// The player asks this index when a song starts, and the user interface asks it for a cover. So the answers come from memory: the
/// class never reads the database and never touches the disk. The OfflineManager fills it from the database and keeps it
/// current. Use the object in the main thread only.
///
/// The index tells that a file is on the list. It does not tell that the file is still on the disk. The caller that opens the file
/// checks it, and tells the manager when the file is gone (OfflineManager::reportLostFile()).
class OfflineLocalFiles : public QObject
{
    Q_OBJECT

public:
    explicit OfflineLocalFiles(QObject *parent = nullptr);

    /// The folder of the files. An empty root or a profile id that is not allowed gives an index without paths.
    void setStorage(const QString &root, const QString &profileId);

    /// Replace the songs with the given relative paths (relative to the folder of the profile, as the database keeps them).
    /// A path that the storage does not accept is left out.
    void setFiles(const QHash<QString, QString> &relativePaths);
    /// Take a song from the index, for example when its file is gone.
    void remove(const QString &songId);

    /// The absolute path of the file of a song. An empty text when the song has no complete file.
    QString songPath(const QString &songId) const;
    bool hasSong(const QString &songId) const
    {
        return m_paths.contains(songId);
    }
    int count() const
    {
        return static_cast<int>(m_paths.size());
    }
    /// The absolute path where the offline file of a cover would be. The file may not exist. Empty without a valid storage.
    QString coverPath(const QString &coverArtId) const;
    /// True when the index has a folder.
    bool hasStorage() const
    {
        return m_storage.isValid() && !m_storage.root().isEmpty();
    }

Q_SIGNALS:
    /// The songs whose path was added, removed, or changed. A new folder changes the paths of all songs.
    void changed(const QStringList &songIds);

private:
    void rebuild(QStringList *changedIds);

    OfflineStorage m_storage{QString(), QString()};
    QHash<QString, QString> m_relative;
    QHash<QString, QString> m_paths;
};
} // namespace Araeplay
