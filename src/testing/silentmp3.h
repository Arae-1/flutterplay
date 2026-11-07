// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>

#include <algorithm>

namespace Araeplay::Testing
{
/// An MP3 stream of silence: MPEG 1 Layer III, 44.1 kHz, stereo, 128 kbit/s, constant bit rate, no tags.
/// Each frame has a valid header and an empty payload, and a decoder plays it as silence. The stream has no length field,
/// so a player must estimate the duration from the number of bytes, like it does for the output of a transcoder.
/// @param seconds the length of the audio, at least 1
inline QByteArray silentMp3(int seconds)
{
    constexpr int samplesPerFrame = 1152;
    constexpr int sampleRate = 44100;
    constexpr int bitRate = 128000;
    constexpr int baseFrameBytes = 144 * bitRate / sampleRate; // 417, and some frames get one padding byte
    const int frames = std::max(1, seconds) * sampleRate / samplesPerFrame;
    // The exact frame size is 417.96 bytes. The padding bit adds one byte so that the mean size is right.
    constexpr double exactFrameBytes = 144.0 * bitRate / sampleRate;
    QByteArray data;
    data.reserve(frames * (baseFrameBytes + 1));
    double remainder = 0.0;
    for (int frame = 0; frame < frames; ++frame) {
        remainder += exactFrameBytes - baseFrameBytes;
        const bool padding = remainder >= 1.0;
        if (padding) {
            remainder -= 1.0;
        }
        // Sync word, MPEG 1, Layer III, no CRC | 128 kbit/s, 44.1 kHz, padding | stereo.
        data.append(char(0xFF));
        data.append(char(0xFB));
        data.append(char(0x90 | (padding ? 0x02 : 0x00)));
        data.append(char(0x00));
        data.append(QByteArray(baseFrameBytes + (padding ? 1 : 0) - 4, '\0'));
    }
    return data;
}

/// The number of bytes of one second of the stream of silentMp3().
inline constexpr int silentMp3BytesPerSecond = 16000;
} // namespace Araeplay::Testing
