// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/clicktrack.h"

#include <QFile>
#include <QtEndian>

namespace Flutterplay
{
namespace
{
constexpr int sampleRate = 8000;
constexpr int clickSamples = 40;
constexpr qint16 clickLevel = 20000;

template<typename T>
void append(QByteArray &data, T value)
{
    const T little = qToLittleEndian(value);
    data.append(reinterpret_cast<const char *>(&little), sizeof(little));
}
} // namespace

bool writeClickTrack(const QString &path, int seconds, QString *error)
{
    if (seconds <= 0) {
        if (error) {
            *error = QStringLiteral("The length must be larger than 0 seconds");
        }
        return false;
    }

    const quint32 sampleCount = quint32(seconds) * sampleRate;
    const quint32 dataSize = sampleCount * sizeof(qint16);

    QByteArray data;
    data.reserve(int(44 + dataSize));
    data.append("RIFF");
    append<quint32>(data, 36 + dataSize);
    data.append("WAVEfmt ");
    append<quint32>(data, 16); // size of the fmt block
    append<quint16>(data, 1); // PCM
    append<quint16>(data, 1); // mono
    append<quint32>(data, sampleRate);
    append<quint32>(data, sampleRate * sizeof(qint16)); // bytes per second
    append<quint16>(data, sizeof(qint16)); // bytes per sample frame
    append<quint16>(data, 16); // bits per sample
    data.append("data");
    append<quint32>(data, dataSize);
    for (quint32 i = 0; i < sampleCount; ++i) {
        append<qint16>(data, (i % sampleRate) < clickSamples ? clickLevel : 0);
    }

    QFile file(path);
    if (!file.open(QIODevice::WriteOnly) || file.write(data) != data.size()) {
        if (error) {
            *error = file.errorString();
        }
        return false;
    }
    return true;
}
} // namespace Flutterplay
