// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinestorage.h"

#include <QCryptographicHash>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QRegularExpression>
#include <QStorageInfo>
#include <QTemporaryFile>

#include <fcntl.h>
#include <unistd.h>

#include <cstdio>

namespace Araeplay
{
namespace
{
const QString kPartSuffix = QStringLiteral(".part");
const QString kMediaFolder = QStringLiteral("media");
const QString kCoversFolder = QStringLiteral("covers");
constexpr qint64 kCopyChunk = 1 << 20;

/// A relative path in the folder of a profile: media or covers, two levels of fan-out, the hash, and for a song the suffix.
const QRegularExpression &layoutPattern()
{
    static const QRegularExpression pattern(QStringLiteral("^(media|covers)/[0-9a-f]{2}/[0-9a-f]{2}/[0-9a-f]{32}(\\.[a-z0-9]{1,8})?$"));
    return pattern;
}

bool isProfileId(const QString &id)
{
    static const QRegularExpression pattern(QStringLiteral("^[A-Za-z0-9_-]+$"));
    return pattern.match(id).hasMatch();
}

QString hashName(const QString &id)
{
    return QString::fromLatin1(QCryptographicHash::hash(id.toUtf8(), QCryptographicHash::Sha256).toHex().left(32));
}

QString fannedPath(const QString &folder, const QString &name)
{
    return folder + QLatin1Char('/') + name.left(2) + QLatin1Char('/') + name.mid(2, 2) + QLatin1Char('/') + name;
}

void syncFile(const QString &path, int flags)
{
    const int descriptor = ::open(QFile::encodeName(path).constData(), flags);
    if (descriptor >= 0) {
        ::fsync(descriptor);
        ::close(descriptor);
    }
}

/// Write the part file to the disk and rename it over the final path. The rename is atomic on the same file system.
bool commitFile(const QString &part, const QString &final, qint64 expectedSize, QString *error)
{
    const QFileInfo info(part);
    if (!info.isFile()) {
        *error = QStringLiteral("The part file %1 does not exist.").arg(part);
        return false;
    }
    if (expectedSize >= 0 && info.size() != expectedSize) {
        *error = QStringLiteral("The part file has %1 bytes. It shall have %2 bytes.").arg(info.size()).arg(expectedSize);
        return false;
    }
    syncFile(part, O_RDONLY);
    if (::rename(QFile::encodeName(part).constData(), QFile::encodeName(final).constData()) != 0) {
        *error = QStringLiteral("The file %1 cannot be renamed to %2.").arg(part, final);
        return false;
    }
    syncFile(QFileInfo(final).absolutePath(), O_RDONLY | O_DIRECTORY);
    return true;
}

struct ManagedFile {
    QString relativePath; ///< From the root: <profile-id>/media/xx/yy/name.
    qint64 size = 0;
};

/// The offline files of all profiles in a root. A file that is not in the layout, and a part file, is not in the list.
QList<ManagedFile> managedFiles(const QString &root)
{
    QList<ManagedFile> files;
    const QDir rootDir(root);
    for (const QString &profile : rootDir.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name)) {
        if (!isProfileId(profile)) {
            continue;
        }
        const QDir profileDir(rootDir.filePath(profile));
        QDirIterator iterator(profileDir.path(), QDir::Files, QDirIterator::Subdirectories);
        while (iterator.hasNext()) {
            iterator.next();
            const QString relative = profileDir.relativeFilePath(iterator.filePath());
            if (layoutPattern().match(relative).hasMatch()) {
                files.append({profile + QLatin1Char('/') + relative, iterator.fileInfo().size()});
            }
        }
    }
    return files;
}

/// Remove the folder and the folders below it that are empty. Return true when the folder is gone.
bool removeEmptyTree(const QString &path)
{
    const QDir dir(path);
    for (const QString &child : dir.entryList(QDir::Dirs | QDir::NoDotAndDotDot)) {
        removeEmptyTree(dir.filePath(child));
    }
    return QDir().rmdir(path);
}

/// Remove the empty folders above a file, up to but not including "stop".
void removeEmptyParents(const QString &filePath, const QString &stop)
{
    QDir dir = QFileInfo(filePath).dir();
    while (dir.path() != stop && dir.path().startsWith(stop + QLatin1Char('/')) && QDir().rmdir(dir.path())) {
        dir.cdUp();
    }
}

QString canonicalOrClean(const QString &path)
{
    const QString canonical = QFileInfo(path).canonicalFilePath();
    return canonical.isEmpty() ? QDir::cleanPath(path) : canonical;
}

/// The path itself when it exists, else the nearest folder above it that exists. QDir::cdUp() does not work in a folder that does not exist.
QString nearestExistingPath(const QString &path)
{
    QString current = QDir::cleanPath(path);
    while (!QFileInfo::exists(current)) {
        const qsizetype slash = current.lastIndexOf(QLatin1Char('/'));
        if (slash <= 0) {
            return QStringLiteral("/");
        }
        current.truncate(slash);
    }
    return current;
}

bool contains(const QString &outer, const QString &inner)
{
    return inner == outer || inner.startsWith(outer + QLatin1Char('/'));
}
} // namespace

OfflineStorage::OfflineStorage(const QString &root, const QString &profileId)
    : m_root(QDir::cleanPath(root))
    , m_profileId(isProfileId(profileId) ? profileId : QString())
{
}

QString OfflineStorage::profileDirectory() const
{
    return isValid() ? m_root + QLatin1Char('/') + m_profileId : QString();
}

QString OfflineStorage::relativeSongPath(const QString &songId, const QString &suffix)
{
    static const QRegularExpression allowed(QStringLiteral("^[a-z0-9]{1,8}$"));
    const QString lower = suffix.toLower();
    return fannedPath(kMediaFolder, hashName(songId)) + QLatin1Char('.') + (allowed.match(lower).hasMatch() ? lower : QStringLiteral("bin"));
}

QString OfflineStorage::relativeCoverPath(const QString &coverArtId)
{
    return fannedPath(kCoversFolder, hashName(coverArtId));
}

QString OfflineStorage::absolutePath(const QString &relativePath) const
{
    if (!isValid() || !layoutPattern().match(relativePath).hasMatch()) {
        return QString();
    }
    return profileDirectory() + QLatin1Char('/') + relativePath;
}

QString OfflineStorage::partPath(const QString &finalPath)
{
    return finalPath + kPartSuffix;
}

bool OfflineStorage::commit(const QString &partFilePath, const QString &finalFilePath, qint64 expectedSize, QString *error) const
{
    return commitFile(partFilePath, finalFilePath, expectedSize, error);
}

bool OfflineStorage::makeParentDirectory(const QString &filePath, QString *error) const
{
    const QString directory = QFileInfo(filePath).absolutePath();
    if (!QDir().mkpath(directory)) {
        *error = QStringLiteral("The folder %1 cannot be created.").arg(directory);
        return false;
    }
    return true;
}

bool OfflineStorage::writeFile(const QString &finalFilePath, const QByteArray &data, QString *error) const
{
    if (!makeParentDirectory(finalFilePath, error)) {
        return false;
    }
    const QString part = partPath(finalFilePath);
    QFile file(part);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate) || file.write(data) != data.size() || !file.flush()) {
        *error = QStringLiteral("The file %1 cannot be written: %2").arg(part, file.errorString());
        file.close();
        QFile::remove(part);
        return false;
    }
    file.close();
    if (!commitFile(part, finalFilePath, data.size(), error)) {
        QFile::remove(part);
        return false;
    }
    return true;
}

bool OfflineStorage::removeFile(const QString &filePath, QString *error) const
{
    if (QFileInfo::exists(filePath) && !QFile::remove(filePath)) {
        *error = QStringLiteral("The file %1 cannot be removed.").arg(filePath);
        return false;
    }
    // Stop at the folders "media" and "covers": they stay.
    for (const QString &folder : {kMediaFolder, kCoversFolder}) {
        removeEmptyParents(filePath, profileDirectory() + QLatin1Char('/') + folder);
    }
    return true;
}

qint64 OfflineStorage::usedBytes() const
{
    qint64 total = 0;
    QDirIterator iterator(profileDirectory(), QDir::Files, QDirIterator::Subdirectories);
    while (iterator.hasNext()) {
        iterator.next();
        total += iterator.fileInfo().size();
    }
    return total;
}

QStringList OfflineStorage::orphanFiles(const QSet<QString> &known) const
{
    QStringList orphans;
    const QDir profileDir(profileDirectory());
    QDirIterator iterator(profileDir.path(), QDir::Files, QDirIterator::Subdirectories);
    while (iterator.hasNext()) {
        iterator.next();
        const QString relative = profileDir.relativeFilePath(iterator.filePath());
        if (!relative.endsWith(kPartSuffix) && !known.contains(relative)) {
            orphans.append(relative);
        }
    }
    orphans.sort();
    return orphans;
}

QStringList OfflineStorage::partFiles() const
{
    QStringList parts;
    const QDir profileDir(profileDirectory());
    QDirIterator iterator(profileDir.path(), QDir::Files, QDirIterator::Subdirectories);
    while (iterator.hasNext()) {
        iterator.next();
        const QString relative = profileDir.relativeFilePath(iterator.filePath());
        if (relative.endsWith(kPartSuffix)) {
            parts.append(relative);
        }
    }
    parts.sort();
    return parts;
}

OfflineStorage::RootProblem OfflineStorage::checkRoot(const QString &root, bool create)
{
    if (!QDir::isAbsolutePath(root)) {
        return RootProblem::NotAbsolute;
    }
    const QFileInfo info(root);
    if (info.exists() && !info.isDir()) {
        return RootProblem::NotADirectory;
    }
    if (!info.exists()) {
        if (create) {
            if (!QDir().mkpath(root)) {
                return RootProblem::CannotCreate;
            }
        } else {
            // The folder can be created when its nearest folder that exists is a folder that we can write to.
            const QFileInfo ancestorInfo(nearestExistingPath(root));
            return ancestorInfo.isDir() && ancestorInfo.isWritable() ? RootProblem::None : RootProblem::CannotCreate;
        }
    }
    // A test with a real file is more exact than the permission bits (read-only mounts, quotas).
    QTemporaryFile probe(QDir(root).filePath(QStringLiteral(".araeplay-probe-XXXXXX")));
    return probe.open() ? RootProblem::None : RootProblem::NotWritable;
}

qint64 OfflineStorage::freeBytes(const QString &root)
{
    const QStorageInfo storage(nearestExistingPath(root));
    return storage.isValid() && storage.isReady() ? storage.bytesAvailable() : -1;
}

OfflineStorage::MoveResult OfflineStorage::copyRoot(const QString &fromRoot,
                                                    const QString &toRoot,
                                                    const std::function<void(const MoveProgress &)> &progress,
                                                    const std::function<bool()> &cancelled)
{
    MoveResult result;
    const QString from = QDir::cleanPath(fromRoot);
    const QString to = QDir::cleanPath(toRoot);
    if (contains(canonicalOrClean(from), canonicalOrClean(to)) || contains(canonicalOrClean(to), canonicalOrClean(from))) {
        result.error = QStringLiteral("The new folder and the old folder shall not be the same and shall not hold each other.");
        return result;
    }
    if (checkRoot(to, true) != RootProblem::None) {
        result.error = QStringLiteral("The folder %1 cannot be used.").arg(to);
        return result;
    }

    const QList<ManagedFile> files = managedFiles(from);
    result.progress.filesTotal = static_cast<int>(files.size());
    for (const ManagedFile &file : files) {
        result.progress.bytesTotal += file.size;
    }
    const qint64 free = freeBytes(to);
    if (free >= 0 && free < result.progress.bytesTotal) {
        result.error = QStringLiteral("The new folder has %1 free bytes. The files need %2 bytes.").arg(free).arg(result.progress.bytesTotal);
        return result;
    }

    QStringList created; // The final paths that this call made. The rollback removes them.
    QString openPart;
    const auto rollback = [&]() {
        if (!openPart.isEmpty()) {
            QFile::remove(openPart);
        }
        for (const QString &path : created) {
            QFile::remove(path);
            removeEmptyParents(path, to);
        }
        if (!openPart.isEmpty()) {
            removeEmptyParents(openPart, to);
        }
    };

    for (const ManagedFile &file : files) {
        if (cancelled && cancelled()) {
            rollback();
            result.cancelled = true;
            result.error = QStringLiteral("The move was cancelled.");
            return result;
        }
        const QString source = from + QLatin1Char('/') + file.relativePath;
        const QString target = to + QLatin1Char('/') + file.relativePath;
        const QFileInfo existing(target);
        if (existing.exists() || existing.isSymLink()) {
            // A file of an earlier move is fine. Any other thing at this path is not.
            if (!(existing.isFile() && existing.size() == file.size)) {
                rollback();
                result.error = QStringLiteral("The path %1 in the new folder is in use.").arg(target);
                return result;
            }
        } else {
            QString error;
            if (!QDir().mkpath(existing.absolutePath())) {
                rollback();
                result.error = QStringLiteral("The folder %1 cannot be created.").arg(existing.absolutePath());
                return result;
            }
            openPart = partPath(target);
            QFile in(source);
            QFile out(openPart);
            bool ok = in.open(QIODevice::ReadOnly) && out.open(QIODevice::WriteOnly | QIODevice::Truncate);
            bool stopped = false;
            while (ok && !in.atEnd()) {
                if (cancelled && cancelled()) {
                    stopped = true;
                    break;
                }
                const QByteArray chunk = in.read(kCopyChunk);
                ok = !chunk.isEmpty() && out.write(chunk) == chunk.size();
            }
            ok = ok && !stopped && out.flush();
            in.close();
            out.close();
            if (stopped) {
                rollback();
                result.cancelled = true;
                result.error = QStringLiteral("The move was cancelled.");
                return result;
            }
            if (!ok || !commitFile(openPart, target, file.size, &error)) {
                rollback();
                result.error = error.isEmpty() ? QStringLiteral("The file %1 cannot be copied.").arg(source) : error;
                return result;
            }
            openPart.clear();
            created.append(target);
        }
        ++result.progress.filesDone;
        result.progress.bytesDone += file.size;
        if (progress) {
            progress(result.progress);
        }
    }
    result.ok = true;
    return result;
}

bool OfflineStorage::removeRoot(const QString &root, QString *error)
{
    bool ok = true;
    const QString clean = QDir::cleanPath(root);
    for (const ManagedFile &file : managedFiles(clean)) {
        const QString path = clean + QLatin1Char('/') + file.relativePath;
        if (!QFile::remove(path)) {
            *error = QStringLiteral("The file %1 cannot be removed.").arg(path);
            ok = false;
        }
    }
    // Part files that a stop left are ours too. Then remove the folders that are empty. A folder with a foreign file stays.
    const QDir rootDir(clean);
    for (const QString &profile : rootDir.entryList(QDir::Dirs | QDir::NoDotAndDotDot)) {
        if (!isProfileId(profile)) {
            continue;
        }
        const QString profilePath = rootDir.filePath(profile);
        for (const QString &folder : {kMediaFolder, kCoversFolder}) {
            QDirIterator iterator(profilePath + QLatin1Char('/') + folder, QDir::Files, QDirIterator::Subdirectories);
            while (iterator.hasNext()) {
                const QString path = iterator.next();
                if (path.endsWith(kPartSuffix)) {
                    QFile::remove(path);
                }
            }
            removeEmptyTree(profilePath + QLatin1Char('/') + folder);
        }
        QDir().rmdir(profilePath);
    }
    return ok;
}
} // namespace Araeplay
