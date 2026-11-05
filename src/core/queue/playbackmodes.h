// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>

namespace Araeplay
{
/// The play modes of the queue that are not the shuffle switch and not the repeat mode. One object holds
/// all of them. The play queue owns it. The queue and the playback controller read it.
///
/// The object only holds values. It does not write them to a file. The application stores the values.
class PlaybackModes : public QObject
{
    Q_OBJECT
    /// Stop when the current song ends. The setting clears itself when it has stopped the playback.
    Q_PROPERTY(bool stopAfterCurrent READ stopAfterCurrent WRITE setStopAfterCurrent NOTIFY stopAfterCurrentChanged)
    /// The way that the shuffle puts the songs in order.
    Q_PROPERTY(ShuffleStyle shuffleStyle READ shuffleStyle WRITE setShuffleStyle NOTIFY shuffleStyleChanged)
    /// When the queue ends, add similar songs and go on.
    Q_PROPERTY(bool autoContinue READ autoContinue WRITE setAutoContinue NOTIFY autoContinueChanged)
    /// How many times the repeat mode "one song" plays the current song again.
    Q_PROPERTY(int repeatCount READ repeatCount WRITE setRepeatCount NOTIFY repeatCountChanged)

public:
    enum ShuffleStyle {
        /// Every song has the same chance, in any order.
        ShuffleRandom,
        /// The albums are in random order. The songs of an album play in the order of the album.
        ShuffleByAlbum,
        /// A song with a higher rating, and a song that played less, comes earlier on average.
        ShuffleWeighted,
    };
    Q_ENUM(ShuffleStyle)

    static constexpr int kMinRepeatCount = 1;
    static constexpr int kMaxRepeatCount = 10;

    explicit PlaybackModes(QObject *parent = nullptr);

    bool stopAfterCurrent() const
    {
        return m_stopAfterCurrent;
    }
    void setStopAfterCurrent(bool stop);
    ShuffleStyle shuffleStyle() const
    {
        return m_shuffleStyle;
    }
    void setShuffleStyle(ShuffleStyle style);
    bool autoContinue() const
    {
        return m_autoContinue;
    }
    void setAutoContinue(bool autoContinue);
    int repeatCount() const
    {
        return m_repeatCount;
    }
    /// The count is limited to the range from kMinRepeatCount to kMaxRepeatCount.
    void setRepeatCount(int count);

Q_SIGNALS:
    void stopAfterCurrentChanged();
    void shuffleStyleChanged();
    void autoContinueChanged();
    void repeatCountChanged();

private:
    bool m_stopAfterCurrent = false;
    ShuffleStyle m_shuffleStyle = ShuffleRandom;
    bool m_autoContinue = false;
    int m_repeatCount = kMinRepeatCount;
};
} // namespace Araeplay
