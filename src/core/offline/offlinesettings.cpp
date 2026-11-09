// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinesettings.h"

#include <QDir>

namespace Araeplay
{
namespace
{
const QString kOriginalKey = QStringLiteral("original");
const QChar kKeySeparator = QLatin1Char('@');
} // namespace

QList<int> OfflineQuality::allowedBitRates()
{
    return {64, 96, 128, 192, 256, 320};
}

QStringList OfflineQuality::allowedFormats()
{
    return {QStringLiteral("mp3"), QStringLiteral("opus"), QStringLiteral("aac")};
}

std::optional<OfflineQuality> OfflineQuality::transcoded(int bitRateKbps, const QString &format)
{
    if (!allowedBitRates().contains(bitRateKbps) || !allowedFormats().contains(format)) {
        return std::nullopt;
    }
    OfflineQuality quality;
    quality.m_bitRateKbps = bitRateKbps;
    quality.m_format = format;
    return quality;
}

std::optional<OfflineQuality> OfflineQuality::fromKey(const QString &key)
{
    if (key == kOriginalKey) {
        return OfflineQuality();
    }
    const qsizetype separator = key.indexOf(kKeySeparator);
    if (separator < 0) {
        return std::nullopt;
    }
    bool isNumber = false;
    const int bitRate = key.mid(separator + 1).toInt(&isNumber);
    if (!isNumber) {
        return std::nullopt;
    }
    const std::optional<OfflineQuality> quality = transcoded(bitRate, key.left(separator));
    // The key must be the exact text of the quality, so "mp3@0192" is not accepted.
    return quality && quality->key() == key ? quality : std::nullopt;
}

QString OfflineQuality::key() const
{
    return isOriginal() ? kOriginalKey : m_format + kKeySeparator + QString::number(m_bitRateKbps);
}

QString OfflineSettings::defaultDirectory(const QString &dataDirectory)
{
    return QDir::cleanPath(dataDirectory + QLatin1String("/offline"));
}

QString OfflineSettings::effectiveDirectory(const QString &dataDirectory) const
{
    return storageDirectory.isEmpty() ? defaultDirectory(dataDirectory) : storageDirectory;
}

QString OfflineSettings::cleanDirectory(const QString &path)
{
    const QString trimmed = path.trimmed();
    if (trimmed.isEmpty() || !QDir::isAbsolutePath(trimmed)) {
        return QString();
    }
    return QDir::cleanPath(trimmed);
}

OfflineSettings OfflineSettings::fromStored(const QString &storageDirectory, const QString &qualityKey, bool storageChosen)
{
    OfflineSettings settings;
    settings.storageDirectory = cleanDirectory(storageDirectory);
    settings.quality = OfflineQuality::fromKey(qualityKey).value_or(OfflineQuality());
    settings.storageChosen = storageChosen;
    return settings;
}
} // namespace Araeplay
