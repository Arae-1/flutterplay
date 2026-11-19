// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QFile>
#include <QString>

#include <QList>

#include <algorithm>
#include <cmath>
#include <numbers>

/// Mono 16 bit WAV files for the tests of the player: a sine tone that a test plays, and the file that the mpv output "pcm" writes.
namespace Wav
{
/// Write a WAV file with a sine of the frequency "hz" and the peak amplitude "amplitude" (1 is full scale). Return "path".
inline QString writeSine(const QString &path, double hz, double seconds, double amplitude = 0.25, int sampleRate = 44100)
{
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly)) {
        qFatal("cannot write %s", qPrintable(path));
    }
    const quint32 samples = static_cast<quint32>(seconds * sampleRate);
    QByteArray header;
    const auto put32 = [&header](quint32 value) {
        for (int i = 0; i < 4; ++i) {
            header.append(static_cast<char>((value >> (8 * i)) & 0xff));
        }
    };
    const auto put16 = [&header](quint16 value) {
        header.append(static_cast<char>(value & 0xff));
        header.append(static_cast<char>(value >> 8));
    };
    header.append("RIFF");
    put32(36 + samples * 2);
    header.append("WAVEfmt ");
    put32(16);
    put16(1); // PCM
    put16(1); // mono
    put32(sampleRate);
    put32(sampleRate * 2);
    put16(2);
    put16(16);
    header.append("data");
    put32(samples * 2);
    file.write(header);
    QByteArray data(static_cast<qsizetype>(samples) * 2, '\0');
    for (quint32 i = 0; i < samples; ++i) {
        const auto value = static_cast<qint16>(std::lround(amplitude * 32767.0 * std::sin(2.0 * std::numbers::pi * hz * i / sampleRate)));
        data[i * 2] = static_cast<char>(value & 0xff);
        data[i * 2 + 1] = static_cast<char>((value >> 8) & 0xff);
    }
    file.write(data);
    return path;
}

/// One tone of writeTones().
struct Tone {
    double hz = 0.0;
    double amplitude = 0.0;
};

/// Write a WAV file with the sum of some sines. The sum is moved into the range of the samples: a sum above full scale clips.
/// With "square" the tones are square waves. Return "path".
inline QString writeTones(const QString &path, const QList<Tone> &tones, double seconds, bool square = false, int sampleRate = 44100, int channels = 1)
{
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly)) {
        qFatal("cannot write %s", qPrintable(path));
    }
    const quint32 samples = static_cast<quint32>(seconds * sampleRate);
    QByteArray header;
    const auto put32 = [&header](quint32 value) {
        for (int i = 0; i < 4; ++i) {
            header.append(static_cast<char>((value >> (8 * i)) & 0xff));
        }
    };
    const auto put16 = [&header](quint16 value) {
        header.append(static_cast<char>(value & 0xff));
        header.append(static_cast<char>(value >> 8));
    };
    header.append("RIFF");
    put32(36 + samples * 2 * channels);
    header.append("WAVEfmt ");
    put32(16);
    put16(1);
    put16(static_cast<quint16>(channels));
    put32(sampleRate);
    put32(sampleRate * 2 * channels);
    put16(static_cast<quint16>(2 * channels));
    put16(16);
    header.append("data");
    put32(samples * 2 * channels);
    file.write(header);
    QByteArray data(static_cast<qsizetype>(samples) * 2 * channels, '\0');
    for (quint32 i = 0; i < samples; ++i) {
        double sum = 0.0;
        for (const Tone &tone : tones) {
            const double phase = std::sin(2.0 * std::numbers::pi * tone.hz * i / sampleRate);
            sum += tone.amplitude * (square ? (phase >= 0.0 ? 1.0 : -1.0) : phase);
        }
        const auto value = static_cast<qint16>(std::lround(std::clamp(sum, -1.0, 1.0) * 32767.0));
        for (int channel = 0; channel < channels; ++channel) {
            data[(i * channels + channel) * 2] = static_cast<char>(value & 0xff);
            data[(i * channels + channel) * 2 + 1] = static_cast<char>((value >> 8) & 0xff);
        }
    }
    file.write(data);
    return path;
}

/// The length of a mono 16 bit WAV file in seconds, or -1 when the file cannot be read.
inline double length(const QString &path, int sampleRate = 44100)
{
    QFile file(path);
    return file.exists() ? static_cast<double>(file.size() - 44) / 2.0 / sampleRate : -1.0;
}

/// The RMS of a mono 16 bit WAV file between two times, or -1 when the file cannot be read or the span is empty.
inline double rms(const QString &path, double fromSeconds, double toSeconds, int sampleRate = 44100)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        return -1.0;
    }
    const QByteArray bytes = file.readAll();
    const qsizetype headerSize = 44;
    double sum = 0.0;
    qsizetype count = 0;
    for (qsizetype frame = static_cast<qsizetype>(fromSeconds * sampleRate); frame < static_cast<qsizetype>(toSeconds * sampleRate); ++frame) {
        const qsizetype at = headerSize + frame * 2;
        if (at + 2 > bytes.size()) {
            break;
        }
        const auto sample = static_cast<qint16>(static_cast<quint8>(bytes[at]) | (static_cast<quint8>(bytes[at + 1]) << 8));
        sum += static_cast<double>(sample) * sample;
        ++count;
    }
    return count > 0 ? std::sqrt(sum / count) : -1.0;
}
} // namespace Wav
