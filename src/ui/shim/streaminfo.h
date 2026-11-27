// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QMetaType>
#include <QObject>
#include <QString>

namespace Flutterplay
{
/// What the player knows about the audio stream that plays now. A value of 0 or an empty text means "not known".
/// The values come from mpv: the decoder (codec, sample rate, channels) and the packets that mpv reads (bit rate).
struct StreamInfo {
    Q_GADGET
    /// The short name of the codec of mpv, for example "opus", "flac", or "mp3".
    Q_PROPERTY(QString codec MEMBER codec)
    /// The bit rate of the audio packets in bits per second. It changes during the playback of a stream with a variable bit rate.
    Q_PROPERTY(int bitRate MEMBER bitRate)
    /// The sample rate in Hz.
    Q_PROPERTY(int sampleRate MEMBER sampleRate)
    Q_PROPERTY(int channels MEMBER channels)

public:
    QString codec;
    int bitRate = 0;
    int sampleRate = 0;
    int channels = 0;

    bool isEmpty() const
    {
        return codec.isEmpty() && bitRate == 0 && sampleRate == 0 && channels == 0;
    }
    /// The bit rate in kilobits per second, rounded. 0 when the bit rate is not known.
    int bitRateKbps() const
    {
        return (bitRate + 500) / 1000;
    }
    friend bool operator==(const StreamInfo &, const StreamInfo &) = default;
};
} // namespace Flutterplay

Q_DECLARE_METATYPE(Flutterplay::StreamInfo)
