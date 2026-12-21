// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QList>
#include <QMetaType>
#include <QObject>
#include <QtNumeric>
#include <QString>

namespace Flutterplay
{
/// The kinds of library item that a user can star. Only a song has a rating and a play count that the user sets.
enum class ItemKind {
    Song,
    Album,
    Artist,
};

// The record types below describe library items. The API parsers produce them,
// the library cache stores them, and the list models show them.
// Each property name is a role name in the list models.

struct Artist {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString sortName MEMBER sortName)
    Q_PROPERTY(int albumCount MEMBER albumCount)
    Q_PROPERTY(QString coverArtId MEMBER coverArtId)
    Q_PROPERTY(QString starredAt MEMBER starredAt)
    Q_PROPERTY(bool starred READ isStarred)
    Q_PROPERTY(int rating MEMBER rating)

public:
    QString id;
    QString name;
    QString sortName;
    int albumCount = 0;
    QString coverArtId;
    QString starredAt; ///< Time stamp text from the server. Empty when the item is not starred.
    int rating = 0;

    bool isStarred() const
    {
        return !starredAt.isEmpty();
    }
};

struct Album {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString sortName MEMBER sortName)
    Q_PROPERTY(QString artistId MEMBER artistId)
    Q_PROPERTY(QString artistName MEMBER artistName)
    Q_PROPERTY(int year MEMBER year)
    Q_PROPERTY(QString genre MEMBER genre)
    Q_PROPERTY(int songCount MEMBER songCount)
    Q_PROPERTY(qint64 durationMs MEMBER durationMs)
    Q_PROPERTY(QString coverArtId MEMBER coverArtId)
    Q_PROPERTY(QString createdAt MEMBER createdAt)
    Q_PROPERTY(QString starredAt MEMBER starredAt)
    Q_PROPERTY(bool starred READ isStarred)
    Q_PROPERTY(int rating MEMBER rating)

public:
    QString id;
    QString name;
    QString sortName;
    QString artistId;
    QString artistName;
    int year = 0;
    QString genre;
    int songCount = 0;
    qint64 durationMs = 0;
    QString coverArtId;
    QString createdAt;
    QString starredAt;
    int rating = 0;

    bool isStarred() const
    {
        return !starredAt.isEmpty();
    }
};

struct Song {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(QString albumId MEMBER albumId)
    Q_PROPERTY(QString albumName MEMBER albumName)
    Q_PROPERTY(QString artistId MEMBER artistId)
    Q_PROPERTY(QString artistName MEMBER artistName)
    Q_PROPERTY(int trackNumber MEMBER trackNumber)
    Q_PROPERTY(int discNumber MEMBER discNumber)
    Q_PROPERTY(qint64 durationMs MEMBER durationMs)
    Q_PROPERTY(int year MEMBER year)
    Q_PROPERTY(QString genre MEMBER genre)
    Q_PROPERTY(QString suffix MEMBER suffix)
    Q_PROPERTY(int bitRate MEMBER bitRate)
    Q_PROPERTY(qint64 size MEMBER size)
    Q_PROPERTY(QString path MEMBER path)
    Q_PROPERTY(QString coverArtId MEMBER coverArtId)
    Q_PROPERTY(QString starredAt MEMBER starredAt)
    Q_PROPERTY(bool starred READ isStarred)
    Q_PROPERTY(int rating MEMBER rating)
    Q_PROPERTY(qint64 playCount MEMBER playCount)
    Q_PROPERTY(QString coverArtKey READ coverArtKey)
    Q_PROPERTY(QString updatedAt MEMBER updatedAt)
    Q_PROPERTY(QString streamUrl MEMBER streamUrl)
    Q_PROPERTY(bool radio READ isRadio)

public:
    QString id{};
    QString title{};
    QString albumId{};
    QString albumName{};
    QString artistId{};
    QString artistName{};
    int trackNumber = 0;
    int discNumber = 0;
    qint64 durationMs = 0;
    int year = 0;
    QString genre{};
    QString suffix{};
    int bitRate = 0;
    qint64 size = 0;
    QString path{};
    QString coverArtId{};
    QString starredAt{};
    int rating = 0;
    qint64 playCount = 0;
    /// The update time of the file on the server (the modification time of the file). Only the native API of Navidrome sends it.
    /// The OpenSubsonic answers hold no such value: their "created" is the time of the first scan or the update time,
    /// depending on a server setting, so the parser does not use it. Empty when the value is not known.
    QString updatedAt{};
    // ReplayGain values. NaN means that the server sent no value.
    double replayGainTrackGain = qQNaN();
    double replayGainAlbumGain = qQNaN();
    double replayGainTrackPeak = qQNaN();
    double replayGainAlbumPeak = qQNaN();
    /// Only the OpenSubsonic answers hold these two values. The native API of Navidrome, which fills the library cache, holds none.
    /// So the library cache does not store them, and the player does not use them.
    double replayGainBaseGain = qQNaN();
    double replayGainFallbackGain = qQNaN();
    /// Direct stream address for an internet radio station. Empty for a library song.
    QString streamUrl{};

    bool isStarred() const
    {
        return !starredAt.isEmpty();
    }

    bool isRadio() const
    {
        return !streamUrl.isEmpty();
    }

    /// The id to ask the server for the cover of the song: the cover art id, else the album, else the song itself.
    /// The server accepts the id of a song or of an album for getCoverArt, so a song with no cover art id still has a cover.
    /// A radio item uses only its own cover art id.
    QString coverArtKey() const
    {
        if (isRadio()) {
            return coverArtId;
        }
        return !coverArtId.isEmpty() ? coverArtId : (!albumId.isEmpty() ? albumId : id);
    }
};

struct Genre {
    Q_GADGET
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(int songCount MEMBER songCount)
    Q_PROPERTY(int albumCount MEMBER albumCount)

public:
    QString name;
    int songCount = 0;
    int albumCount = 0;
};

struct Playlist {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString owner MEMBER owner)
    Q_PROPERTY(bool isPublic MEMBER isPublic)
    Q_PROPERTY(int songCount MEMBER songCount)
    Q_PROPERTY(qint64 durationMs MEMBER durationMs)
    Q_PROPERTY(QString updatedAt MEMBER updatedAt)
    Q_PROPERTY(QString coverArtId MEMBER coverArtId)
    Q_PROPERTY(bool isSmart MEMBER isSmart)
    Q_PROPERTY(QString comment MEMBER comment)
    Q_PROPERTY(QString rulesJson MEMBER rulesJson)
    Q_PROPERTY(bool isTracksEditable READ isTracksEditable)

public:
    QString id;
    QString name;
    QString owner;
    bool isPublic = false;
    int songCount = 0;
    qint64 durationMs = 0;
    QString updatedAt;
    QString coverArtId;
    bool isSmart = false;
    QString comment;
    QString rulesJson;

    bool isTracksEditable() const
    {
        return !isSmart;
    }
};

/// An album with its songs, as getAlbum returns it.
struct AlbumDetail {
    Album album;
    QList<Song> songs;
};

/// A playlist with its songs, as getPlaylist returns it.
struct PlaylistDetail {
    Playlist playlist;
    QList<Song> songs;
};

/// The starred items of the user, as getStarred2 returns them.
struct StarredItems {
    QList<Artist> artists;
    QList<Album> albums;
    QList<Song> songs;
};

/// The result of a search3 call: the artists, albums, and songs that match.
struct SearchResults {
    QList<Artist> artists;
    QList<Album> albums;
    QList<Song> songs;
};

/// The play queue that the server stores for the user.
struct ServerPlayQueue {
    QList<Song> songs;
    int currentIndex = -1; ///< -1 when the queue is empty.
    qint64 positionMs = 0; ///< The position in the current song.
    QString changed; ///< Time stamp text. Empty when the server does not report it.
    QString changedBy; ///< The client name of the last writer. Empty when the server does not report it.
};

/// What a server can do beyond the base API, from getOpenSubsonicExtensions.
struct ServerCapabilities {
    bool indexBasedQueue = false; ///< getPlayQueueByIndex and savePlayQueueByIndex.
    bool formPost = false; ///< The server reads the arguments from a POST body.
    bool transcodeOffset = false; ///< The call "stream" starts a song at the parameter "timeOffset", also when the server transcodes it.
    bool songLyrics = false; ///< The call getLyricsBySongId answers with structured lyrics.
};

/// One word cue in a line of lyrics. The start and the end are in milliseconds from the start of the song.
struct LyricCue {
    qint64 startMs = 0;
    qint64 endMs = 0;
    QString text;

    friend bool operator==(const LyricCue &, const LyricCue &) = default;
};

/// One line of lyrics. The start is in milliseconds from the start of the song. A line of unsynced lyrics has the start 0.
struct LyricLine {
    qint64 startMs = 0;
    QString text;
    QList<LyricCue> cues{};

    friend bool operator==(const LyricLine &, const LyricLine &) = default;
};

/// One set of lyrics of a song, as getLyricsBySongId gives it (the element structuredLyrics).
struct StructuredLyrics {
    bool synced = false;
    /// In milliseconds. A positive value means that the lines appear sooner. This is already applied to "lines".
    qint64 offsetMs = 0;
    QString language;
    QString kind;
    QList<LyricLine> lines;
};

/// The state of the library scan on the server.
struct ScanStatus {
    bool scanning = false;
    qint64 count = 0;
    QString lastScan; ///< Time stamp text. Empty when the server does not report it.
};

/// What the server tells about itself in the reply to ping.
struct ServerInfo {
    QString apiVersion;
    QString serverType;
    QString serverVersion;
    bool openSubsonic = false;
};

/// A bookmark of a song on the server, as getBookmarks returns it.
struct Bookmark {
    Q_GADGET
    Q_PROPERTY(Flutterplay::Song entry MEMBER entry CONSTANT)
    Q_PROPERTY(qint64 positionMs MEMBER positionMs)
    Q_PROPERTY(QString comment MEMBER comment)
    Q_PROPERTY(QString username MEMBER username)
    Q_PROPERTY(QString createdAt MEMBER createdAt)
    Q_PROPERTY(QString changedAt MEMBER changedAt)

public:
    Song entry;
    qint64 positionMs = 0;
    QString comment;
    QString username;
    QString createdAt;
    QString changedAt;
};

/// An internet radio station on the server, as getInternetRadioStations returns it.
struct InternetRadioStation {
    Q_GADGET
    Q_PROPERTY(QString id MEMBER id)
    Q_PROPERTY(QString name MEMBER name)
    Q_PROPERTY(QString streamUrl MEMBER streamUrl)
    Q_PROPERTY(QString homePageUrl MEMBER homePageUrl)
    Q_PROPERTY(QString coverArtId MEMBER coverArtId)

public:
    QString id;
    QString name;
    QString streamUrl;
    QString homePageUrl;
    QString coverArtId;
};

/// One page of a list, with the total number of items on the server (-1 when unknown).
template<typename T>
struct Page {
    QList<T> items;
    int totalCount = -1;
};
} // namespace Flutterplay

Q_DECLARE_METATYPE(Flutterplay::Artist)
Q_DECLARE_METATYPE(Flutterplay::Album)
Q_DECLARE_METATYPE(Flutterplay::Song)
Q_DECLARE_METATYPE(Flutterplay::Genre)
Q_DECLARE_METATYPE(Flutterplay::Playlist)
Q_DECLARE_METATYPE(Flutterplay::Bookmark)
Q_DECLARE_METATYPE(Flutterplay::InternetRadioStation)
