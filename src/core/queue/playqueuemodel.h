// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/queue/playbackmodes.h"

#include <QAbstractListModel>
#include <QHash>
#include <QList>
#include <QRandomGenerator>
#include <QVariant>

#include <functional>

namespace Araeplay
{
/// The play queue: an ordered list of songs with a current song, a shuffle mode, and a repeat mode.
///
/// The rows are in the order that the user sees. The same song can be in the queue more than once.
/// The role names are the property names of Song (see records.h), plus "isCurrent".
///
/// With shuffle on, the model keeps a play order next to the rows. The rows do not change.
/// The shuffle style of the play modes selects how the play order is random. The play order
/// is new when the shuffle turns on and when the style changes.
/// The next and the previous song follow the play order. A song that is added later goes to a
/// random place in the part of the play order that has not played yet.
///
/// The current index is -1 when the queue is empty. A queue that has songs always has a current song.
/// The model does not play anything. It only says which song is next.
class PlayQueueModel : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    Q_PROPERTY(int currentIndex READ currentIndex NOTIFY currentIndexChanged)
    Q_PROPERTY(bool shuffle READ shuffle WRITE setShuffle NOTIFY shuffleChanged)
    Q_PROPERTY(RepeatMode repeat READ repeat WRITE setRepeat NOTIFY repeatChanged)
    Q_PROPERTY(Araeplay::PlaybackModes *modes READ modes CONSTANT)

public:
    enum RepeatMode {
        RepeatOff,
        RepeatAll,
        /// Play the current song again. The count of repeats is in the play modes. The playback controller
        /// counts the repeats and then sets the mode back to RepeatOff.
        RepeatOne,
    };
    Q_ENUM(RepeatMode)

    /// Tells if a song can play now. The offline mode sets one: a song that is not ready offline cannot play.
    using PlayableFilter = std::function<bool(const Song &)>;

    explicit PlayQueueModel(QObject *parent = nullptr);

    /// Set the function that tells which songs can play, or an empty function when all songs can. The queue keeps all songs in all cases.
    /// Only the order of play skips the songs that cannot play: nextIndex(), previousIndex(), goToNext(), and goToPrevious() never give such
    /// a song. The function shall be fast and shall not read a database. A call sends playableChanged().
    void setPlayableFilter(PlayableFilter filter);
    /// The filter gives other answers now, for example because the files of the offline cache changed. Sends playableChanged().
    void refreshPlayable();
    /// True when the song in the row can play. A row outside the queue gives false.
    bool isPlayable(int row) const;

    int count() const
    {
        return static_cast<int>(m_entries.size());
    }
    int currentIndex() const
    {
        return m_current;
    }
    bool shuffle() const
    {
        return m_shuffle;
    }
    void setShuffle(bool shuffle);
    RepeatMode repeat() const
    {
        return m_repeat;
    }
    void setRepeat(RepeatMode repeat);
    PlaybackModes *modes() const
    {
        return m_modes;
    }

    /// The songs in the order of the rows.
    QList<Song> songs() const;
    /// The song in a row. An empty song for a row outside the queue.
    Song songAt(int row) const;
    /// The current song. An empty song when the queue is empty.
    Song currentSong() const
    {
        return songAt(m_current);
    }

    /// The id of the current entry. It is unique for each entry of the queue, also for a song that is in the queue twice,
    /// and it stays the same while the entry is in the queue. 0 when the queue is empty. Ids are not reused.
    quint64 currentEntryId() const
    {
        return currentUid();
    }

    /// The row of the song that follows the current song in the play order and can play. -1 when there is none.
    /// At the end of the play order the result is the first row when the repeat mode is RepeatAll.
    /// The repeat mode RepeatOne does not change the result. The player handles it.
    /// The songs that cannot play (see setPlayableFilter()) are skipped. "skipped" gets their number.
    int nextIndex(int *skipped = nullptr) const;
    /// The rows of the songs after the current song in the play order, in that order. The repeat mode does not add rows.
    QList<int> upcomingRows() const;
    /// The row of the song before the current song in the play order that can play. -1 when there is none. "skipped" is as for nextIndex().
    int previousIndex(int *skipped = nullptr) const;

    /// Set the current song. Return false when the row is outside the queue.
    Q_INVOKABLE bool setCurrentIndex(int row);
    /// Make the song after the current song the current song. Return false when there is none.
    bool goToNext();
    /// Make the song before the current song the current song. Return false when there is none.
    bool goToPrevious();

    /// Add songs at the end of the queue.
    void append(const QList<Song> &songs);
    /// Add songs after the current song. With shuffle on, they also play next.
    void playNext(const QList<Song> &songs);
    /// Replace the whole queue. The song in the row "startRow" becomes the current song.
    /// An empty list or a row outside the list gives the current row 0 (or -1 for an empty list).
    /// The signal currentSongChanged() comes before the views get the change of the rows (modelReset()). The player then starts the
    /// audio before the views build their rows.
    void replace(const QList<Song> &songs, int startRow = 0);
    /// Remove one song. When it is the current song, the next song in the play order becomes the current song.
    /// When there is no next song, the previous song becomes the current song.
    Q_INVOKABLE bool removeAt(int row);
    /// Move one song to the row "to". The current song stays the same song.
    Q_INVOKABLE bool move(int from, int to);
    Q_INVOKABLE void clear();

    /// Change the data of every entry that holds the song with this id, for example its star or its rating. The entries, their
    /// order, and the current song stay as they are, so currentSongChanged() does not come. A change of the data of the current
    /// song comes as currentSongDataChanged().
    void updateSong(const QString &songId, const std::function<void(Song &)> &change);

    /// The song in a row as a QVariant that holds the Song. Invalid for a wrong row.
    Q_INVOKABLE QVariant item(int row) const;

    /// Make the shuffle reproducible. For tests.
    void seedRandom(quint32 seed)
    {
        m_random.seed(seed);
    }

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

Q_SIGNALS:
    void countChanged();
    void currentIndexChanged();
    /// The current song is another entry than before. This includes the loss of the current song.
    /// The signal also comes when the new current song has the same row or the same song id.
    void currentSongChanged();
    /// The data of the current song changed with updateSong(). The current song is the same entry.
    void currentSongDataChanged();
    /// Songs were added, removed, moved, or replaced. The current song alone does not cause this signal.
    void contentChanged();
    void shuffleChanged();
    void repeatChanged();
    /// The filter of the songs that can play changed, or gives other answers. The song that follows can be another one.
    void playableChanged();

private:
    struct Entry {
        quint64 uid = 0; ///< Identifies the entry for its whole life, also when the same song is in the queue twice.
        Song song;
    };

    int rowOfUid(quint64 uid) const;
    quint64 currentUid() const;
    /// The position of the current entry in the play order, or -1.
    int orderPosition() const;
    /// Build the map from entry uid to row index again.
    void rebuildRowsByUid();
    /// Build the play order again from the rows (shuffle off) or at random (shuffle on).
    /// With shuffle on, the current entry comes first and the other entries follow in the shuffle style.
    void rebuildOrder();
    void insertEntries(int row, const QList<Song> &songs, bool playNextInOrder);
    /// Make a row the current row without a change of the play order. Used to follow the play order.
    bool moveCursor(int row);
    /// Emit the signals for a change of the current row from "previousUid" and "previousRow".
    /// With "songAnnounced" the signal currentSongChanged() came already, from announceSongBeforeViews().
    void announceCurrent(int previousRow, quint64 previousUid, bool songAnnounced = false);
    /// Emit currentSongChanged() when the current entry is not the entry "previousUid". Call it before the end of a change of the
    /// rows that adds the entries. Return true when it emitted the signal.
    bool announceSongBeforeViews(quint64 previousUid);

    QList<Entry> m_entries;
    PlayableFilter m_playable;
    QHash<quint64, int> m_rowsByUid; ///< Maps the uid of an entry to its row in m_entries.
    QList<quint64> m_order; ///< The uids of all entries in the play order.
    int m_current = -1;
    bool m_shuffle = false;
    RepeatMode m_repeat = RepeatOff;
    quint64 m_nextUid = 1;
    QRandomGenerator m_random;
    PlaybackModes *m_modes;
    int m_isCurrentRole = 0;
};
} // namespace Araeplay
