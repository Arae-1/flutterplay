// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/player/streaminfo.h"

#include <QObject>
#include <QString>

namespace Araeplay
{
/// The texts about an audio stream for the user. A value that is not known gives no text, so the user never sees "0 kbps".
class StreamFormat : public QObject
{
    Q_OBJECT

public:
    explicit StreamFormat(QObject *parent = nullptr);

    /// "128 kbps". Empty when @p kbps is 0 or less.
    Q_INVOKABLE static QString bitRate(int kbps);
    /// "mono", "stereo", or "6 channels". Empty when @p count is 0 or less.
    Q_INVOKABLE static QString channels(int count);
    /// "44.1 kHz" or "48 kHz". Empty when @p hertz is 0 or less.
    Q_INVOKABLE static QString sampleRate(int hertz);
    /// The display name of a codec name of mpv, for example "Opus" for "opus". Empty when @p codec is empty.
    Q_INVOKABLE static QString codec(const QString &codec);

    /// The stream that the server gave: the file suffix and the bit rate of the song record, for example "FLAC 1000 kbps".
    /// Empty when the record has neither.
    Q_INVOKABLE static QString source(const Song &song);
    /// The stream that plays: for example "Opus 128 kbps, 48 kHz, stereo". Only the known values are in the text.
    Q_INVOKABLE static QString playing(const StreamInfo &info);
};
} // namespace Araeplay
