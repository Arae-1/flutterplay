// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/offline/offlineerror.h"
#include "core/library/librarystore.h"

#include <QHash>
#include <QList>
#include <QSet>
#include <QString>
#include <QStringList>

#include <functional>
#include <optional>

namespace Araeplay
{
/// What a pin is for. The numbers are stored.
enum class PinKind {
    Song = 0,
    Album = 1,
    Playlist = 2,
};

/// The transfer state of the file of a song. The numbers are stored.
enum class FileState {
    Queued = 0,
    Downloading = 1,
    Ready = 2,
    Failed = 3,
};

/// How the song stands to the server. It does not depend on the transfer state. The numbers are stored.
enum class RemoteState {
    Current = 0, ///< The server has the song as it was at download time, or the song was not downloaded yet.
    Changed = 1, ///< The server has a different file. The old file stays playable until a new file is final.
    Missing = 2, ///< The server has no more the song. The file stays until the user unpins the song.
};

/// What the server told about a song when its file was made.
struct ServerFileInfo {
    qint64 size = 0;
    QString suffix;
    /// The update time of the file on the server (native API "updatedAt"). Navidrome gives no checksum.
    QString marker;

    friend bool operator==(const ServerFileInfo &, const ServerFileInfo &) = default;
};

/// The record of the file of one song.
struct OfflineFile {
    QString songId;
    FileState state = FileState::Queued;
    RemoteState remote = RemoteState::Current;
    /// Relative to the folder of the profile (see OfflineStorage). Empty until a complete file is on the disk.
    QString path;
    qint64 size = 0; ///< The size of the file on the disk. 0 without a file.
    QString suffix; ///< The suffix of the file on the disk. It differs from the suffix of the song when the file is a transcode.
    QString contentType;
    QString quality; ///< The key text of the OfflineQuality of the file. Empty without a file.
    ServerFileInfo server;
    qint64 bytesDone = 0; ///< The progress of the running download.
    qint64 requestedAt = 0; ///< In milliseconds since 1 January 1970.
    qint64 finishedAt = 0;
    OfflineError error; ///< The reason of the last failure. None otherwise.
    /// The header "Last-Modified" of the answer that the part file comes from. Empty without a part file or without a value.
    QString partValidator;

    /// A complete file is on the disk. A file that is queued again for a new quality or a changed song still has a file.
    bool hasFile() const
    {
        return !path.isEmpty();
    }
};

/// The sum of the files of the needed songs.
struct OfflineFileCounts {
    int queued = 0;
    int downloading = 0;
    int ready = 0; ///< The state Ready.
    int failed = 0;
    qint64 readyBytes = 0; ///< The size of the files on the disk, for all needed songs that have a file.
    /// The sum of the sizes that the library cache has for the songs that are Queued, Downloading, or Failed and have no file.
    /// It is the size of the original files. A transcode is smaller, so the value is an upper limit.
    qint64 pendingBytes = 0;
};

/// The data of a file that a download has finished and that is final on the disk.
struct FinishedFile {
    QString songId;
    QString path; ///< Relative to the folder of the profile.
    qint64 size = 0;
    QString suffix;
    QString contentType;
    QString quality;
    ServerFileInfo server;
};

/// A pin with the sum of the state of its songs.
struct OfflinePin {
    PinKind kind = PinKind::Song;
    QString itemId;
    QString name;
    QString coverArtId;
    qint64 pinnedAt = 0;
    int songCount = 0;
    int playableCount = 0; ///< Songs with a complete file.
    int pendingCount = 0; ///< Songs that are queued or downloading.
    int failedCount = 0;
    int changedCount = 0; ///< Songs that are changed on the server.
    int missingCount = 0; ///< Songs that the server has not any more.
    qint64 bytes = 0; ///< The size of the files of the songs.
};

/// The lyrics of a needed song. "found" is false when the lookup found none.
struct OfflineLyrics {
    bool found = false;
    QString source; ///< For example "server" or "lrclib".
    /// The offset of the lines is already applied. The stored lyrics have the offset 0.
    StructuredLyrics lyrics;
};

/// The pins and the files of the offline cache, in the database of the library cache.
///
/// The class uses the connection of a LibraryStore. So it runs on the thread of that store, in the same order as the other jobs
/// of the library service, and the application has one connection that writes. Make one object inside a job:
///
///     service.run<bool>([=](LibraryStore &store) { return OfflineStore(store).pinSong(id, name, cover); }, ...);
///
/// The object is cheap. It holds a reference. Each write is one transaction. Do not call a function inside a transaction of another store.
///
/// A song is "needed" when a member row of one pin names it. There is no counter: the rows are the count. One song has one record and
/// one file, also when many pins need it.
class OfflineStore
{
public:
    explicit OfflineStore(LibraryStore &library);

    /// The text of the last error. Empty when the last call worked.
    QString lastError() const
    {
        return m_lastError;
    }

    // Pins.
    /// Pin an item, or update the name and the cover of a pin that exists. The member list replaces the members of the pin.
    /// A song that is new gets a record with the state Queued. The pin of a song has one member: the song.
    bool pin(PinKind kind, const QString &itemId, const QString &name, const QString &coverArtId, const QStringList &songIds);
    bool pinSong(const QString &songId, const QString &name, const QString &coverArtId);
    /// Replace the members of a pin that exists, for example after a sync of an album or a playlist. The members of other pins stay.
    /// A song that no pin needs now has a record that "filesToRemove" lists. Return false when the pin does not exist.
    bool setMembers(PinKind kind, const QString &itemId, const QStringList &songIds);
    /// Change the name and the cover art id of a pin that exists. Return false when the pin does not exist.
    bool updatePinInfo(PinKind kind, const QString &itemId, const QString &name, const QString &coverArtId);
    /// Remove a pin and its members. The records and the files stay until "removeFile".
    bool unpin(PinKind kind, const QString &itemId);
    std::optional<OfflinePin> pinById(PinKind kind, const QString &itemId) const;
    /// All pins with a summary, sorted by name.
    QList<OfflinePin> pins() const;
    /// The songs of a pin in the order of the member list. The songs of a pin that does not exist: none.
    QStringList memberSongIds(PinKind kind, const QString &itemId) const;

    // Needed songs.
    bool isNeeded(const QString &songId) const;
    QStringList neededSongIds() const;
    /// The state of a needed song.
    struct NeededSong {
        FileState state = FileState::Queued;
        bool hasFile = false; ///< A complete file is on the disk.
        OfflineError error; ///< The reason of the state Failed. None otherwise.
    };
    /// The state of each needed song, by song id. One query.
    QHash<QString, NeededSong> neededSongs() const;
    /// The ids to ask the server for the covers: the cover of each needed song (else its album), and the covers of the pins.
    QStringList neededCoverArtIds() const;

    // Files.
    std::optional<OfflineFile> file(const QString &songId) const;
    /// The record of a needed song that has a complete file. Nothing for a song that is not needed.
    std::optional<OfflineFile> playableFile(const QString &songId) const;
    QStringList playableSongIds() const;
    /// The relative path of the file of each playable song, by song id.
    QHash<QString, QString> playablePaths() const;
    /// The paths of all records that have a file. Use it for OfflineStorage::orphanFiles().
    QSet<QString> knownPaths() const;
    /// The needed songs with the state Queued that the server has (not Missing), oldest request first. At most "limit" records.
    QList<OfflineFile> filesToDownload(int limit) const;
    /// The records of the songs that no pin needs. The caller removes the file and then calls removeFile.
    QList<OfflineFile> filesToRemove() const;

    /// The counts of the needed songs by state, and their sizes.
    OfflineFileCounts fileCounts() const;

    bool markDownloading(const QString &songId);
    /// Store the validator of the part file (see OfflineFile::partValidator). It stays until the file is final or the song changes.
    bool setPartValidator(const QString &songId, const QString &validator);
    /// A download that stopped: Downloading becomes Queued. The part file and the validator stay. Use it for a pause and for the wait
    /// before a new try.
    bool requeue(const QString &songId);
    /// Store the bytes of the running download. It changes only a record with the state Downloading.
    bool setProgress(const QString &songId, qint64 bytesDone);
    /// The state Failed with a reason. A file that exists stays playable.
    bool markFailed(const QString &songId, const OfflineError &error);
    /// Record a file that is final on the disk: the state Ready, a state Changed becomes Current. When the song had a file at another
    /// path, "replacedPath" gets the old relative path, and the caller removes that file. Otherwise it gets an empty text.
    bool recordFinished(const FinishedFile &file, QString *replacedPath = nullptr);
    /// The file is not on the disk any more. The record loses the file, gets the state Queued, and the downloader makes the file again.
    /// A record without a file does nothing.
    bool markFileLost(const QString &songId);
    /// The server has another file. Only a record with a file and the state Current changes: it gets Changed and Queued.
    bool markChanged(const QString &songId);
    /// The server has no more the song.
    bool markMissing(const QString &songId);
    /// The server has the song again: Missing becomes Current.
    bool markPresent(const QString &songId);
    /// After a restart: a download that was running becomes Queued.
    bool resetInterrupted();
    /// Failed becomes Queued.
    bool retryFailed();
    /// Queue again the files that have another quality than "qualityKey" (the files with the state Ready or Failed, and not Missing).
    /// Return the number of records, or -1 on failure.
    int requeueForQuality(const QString &qualityKey);
    /// Remove the record of a song that no pin needs, and its lyrics. Return false for a song that is needed.
    /// Return true when there is no record. Call it after the file is removed from the disk.
    bool removeFile(const QString &songId);

    // Lyrics.
    /// Store the lyrics of a needed song, or "no lyrics" with an empty value. Return false for a song that is not needed.
    bool setLyrics(const QString &songId, const std::optional<StructuredLyrics> &lyrics, const QString &source);
    std::optional<OfflineLyrics> lyrics(const QString &songId) const;
    /// The needed songs that have no lyrics record. Also a song that has "no lyrics" has a record.
    QStringList songsWithoutLyrics() const;
    /// The songs that have a lyrics record, also a record "none".
    QSet<QString> songsWithLyrics() const;

private:
    bool exec(const QString &sql, const QVariantList &binds = {});
    bool transaction(const std::function<bool()> &body);
    bool fail(const QString &message);
    bool replaceMembers(PinKind kind, const QString &itemId, const QStringList &songIds);
    QStringList stringColumn(const QString &sql, const QVariantList &binds = {}) const;
    QList<OfflineFile> files(const QString &where, const QVariantList &binds, const QString &tail = {}) const;

    LibraryStore &m_library;
    mutable QString m_lastError;
};
} // namespace Araeplay
