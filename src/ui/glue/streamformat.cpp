// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/streamformat.h"

#include <KLocalizedString>

#include <QHash>
#include <QStringList>

namespace Araeplay
{
namespace
{
/// The parts that are not empty, joined with @p separator.
QString join(const QStringList &parts, const QString &separator)
{
    QStringList kept;
    for (const QString &part : parts) {
        if (!part.isEmpty()) {
            kept.append(part);
        }
    }
    return kept.join(separator);
}
} // namespace

StreamFormat::StreamFormat(QObject *parent)
    : QObject(parent)
{
}

QString StreamFormat::bitRate(int kbps)
{
    return kbps > 0 ? i18nc("@info bit rate in kilobits per second", "%1 kbps", QString::number(kbps)) : QString();
}

QString StreamFormat::channels(int count)
{
    if (count <= 0) {
        return {};
    }
    if (count == 1) {
        return i18nc("@info audio channel layout", "mono");
    }
    if (count == 2) {
        return i18nc("@info audio channel layout", "stereo");
    }
    return i18ncp("@info audio channel layout", "%1 channel", "%1 channels", count);
}

QString StreamFormat::sampleRate(int hertz)
{
    if (hertz <= 0) {
        return {};
    }
    // One decimal place at most: 44100 Hz is 44.1 kHz, and 48000 Hz is 48 kHz.
    const QString kilohertz = QString::number(hertz / 1000.0, 'f', hertz % 1000 == 0 ? 0 : 1);
    return i18nc("@info sample rate in kilohertz", "%1 kHz", kilohertz);
}

QString StreamFormat::codec(const QString &codec)
{
    static const QHash<QString, QString> names{
        {QStringLiteral("opus"), QStringLiteral("Opus")},
        {QStringLiteral("vorbis"), QStringLiteral("Vorbis")},
        {QStringLiteral("mp3"), QStringLiteral("MP3")},
        {QStringLiteral("aac"), QStringLiteral("AAC")},
        {QStringLiteral("flac"), QStringLiteral("FLAC")},
        {QStringLiteral("alac"), QStringLiteral("ALAC")},
    };
    if (codec.startsWith(QLatin1String("pcm_"))) {
        return QStringLiteral("PCM");
    }
    return names.value(codec, codec.toUpper());
}

QString StreamFormat::source(const Song &song)
{
    return join({song.suffix.toUpper(), bitRate(song.bitRate)}, QStringLiteral(" "));
}

QString StreamFormat::playing(const StreamInfo &info)
{
    const QString format = join({codec(info.codec), bitRate(info.bitRateKbps())}, QStringLiteral(" "));
    return join({format, sampleRate(info.sampleRate), channels(info.channels)}, QStringLiteral(", "));
}
} // namespace Araeplay
