// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QList>
#include <QSet>
#include <QString>
#include <QStringList>

#include <functional>

namespace Araeplay
{
/// The files of the offline cache of one server profile, in a root folder.
///
/// The layout is `<root>/<profile-id>/media/<xx>/<yy>/<name>.<suffix>` for the songs and
/// `<root>/<profile-id>/covers/<xx>/<yy>/<name>` for the covers. `<name>` is a hash of the id, because an id comes from the
/// server and may hold characters that are not safe in a path, and because some file systems ignore the case of a name.
/// `<xx>` and `<yy>` are the first four hex digits of the hash.
///
/// The paths that the database keeps are relative to the folder of the profile (`media/ab/cd/<name>.<suffix>`), so a move of the
/// root does not change the database.
///
/// The class has no state that changes. Each call goes to the file system. Use it on any one thread.
class OfflineStorage
{
public:
    /// The profile id is a folder name. A profile id that is empty or has a character other than a letter, a digit, "-", or "_" is not allowed.
    OfflineStorage(const QString &root, const QString &profileId);

    /// False when the profile id is not allowed. Then every path function returns an empty text and every write fails.
    bool isValid() const
    {
        return !m_profileId.isEmpty();
    }
    QString root() const
    {
        return m_root;
    }
    /// `<root>/<profile-id>`.
    QString profileDirectory() const;

    // Paths.
    /// The relative path of the file of a song. The suffix is made lower case and must be 1 to 8 letters or digits, else it is "bin".
    static QString relativeSongPath(const QString &songId, const QString &suffix);
    /// The relative path of the file of a cover.
    static QString relativeCoverPath(const QString &coverArtId);
    /// The absolute path of a relative path of the database. Return an empty text for a path that is not one of the two layouts above,
    /// for example a path with "..", an absolute path, or an empty text.
    QString absolutePath(const QString &relativePath) const;
    /// The name of the file that a download writes: the final path and ".part".
    static QString partPath(const QString &finalPath);

    // Writing.
    /// Make a file final: write the data of the part file to the disk, then rename it to the final path.
    /// A file that is already at the final path is replaced in one step, so a reader sees the old or the new file.
    /// Return false when the size of the part file is not "expectedSize" (use -1 to skip the check), or when a step fails.
    /// The part file stays when the call fails.
    bool commit(const QString &partFilePath, const QString &finalFilePath, qint64 expectedSize, QString *error) const;
    /// Write the data to the part file and make it final. The folders are created.
    bool writeFile(const QString &finalFilePath, const QByteArray &data, QString *error) const;
    /// Create the folder of a file.
    bool makeParentDirectory(const QString &filePath, QString *error) const;

    // Removing.
    /// Remove a file and the folders that it leaves empty, up to the folder of the profile. Return true also when the file does not exist.
    bool removeFile(const QString &filePath, QString *error) const;

    // Questions.
    /// The sum of the sizes of all files of the profile, also the part files.
    qint64 usedBytes() const;
    /// The relative paths of the files of the profile (no part files) that are not in "known".
    QStringList orphanFiles(const QSet<QString> &known) const;
    /// The relative paths of the part files of the profile.
    QStringList partFiles() const;

    // The root folder.
    enum class RootProblem {
        None,
        NotAbsolute,
        NotADirectory, ///< The path exists and is not a folder.
        CannotCreate,
        NotWritable,
    };
    /// Check that a root folder can be used. The call creates the folder when "create" is true and the folder does not exist.
    static RootProblem checkRoot(const QString &root, bool create);
    /// The free space in bytes of the file system that has the folder, or of its nearest folder that exists. -1 when it is not known.
    static qint64 freeBytes(const QString &root);

    // Move.
    struct MoveProgress {
        int filesDone = 0;
        int filesTotal = 0;
        qint64 bytesDone = 0;
        qint64 bytesTotal = 0;
    };
    struct MoveResult {
        bool ok = false;
        bool cancelled = false;
        QString error;
        MoveProgress progress;
    };
    /// Copy all offline files of all profiles from one root to another. The old files stay. The call checks each copy by its size.
    /// After a failure or a cancel, the call removes the files that it copied. Then the old root is complete and no file is lost.
    /// "progress" runs after each file. "cancelled" is asked before each file and during the copy of the files.
    /// The roots shall not be the same and shall not hold each other. The new root can be on another file system.
    static MoveResult copyRoot(const QString &fromRoot,
                               const QString &toRoot,
                               const std::function<void(const MoveProgress &)> &progress,
                               const std::function<bool()> &cancelled);
    /// Remove the offline files of all profiles from a root, after a copy and after the switch of the setting.
    /// Files that are not offline files are never removed. Return false when a file could not be removed.
    static bool removeRoot(const QString &root, QString *error);

private:
    QString m_root;
    QString m_profileId;
};
} // namespace Araeplay
