// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QList>
#include <QString>
#include <QStringList>

#include <optional>

namespace Araeplay
{
/// The quality of the files that the offline cache downloads: the original file, or a transcode.
/// A value of this type is always valid. The functions that make one return nothing for a value that is not allowed.
class OfflineQuality
{
public:
    /// The original file, without transcoding.
    OfflineQuality() = default;

    /// A transcode with a bit rate in kbit/s and a format. Return nothing when the bit rate or the format is not allowed.
    static std::optional<OfflineQuality> transcoded(int bitRateKbps, const QString &format);
    /// Read the text of key(). Return nothing for a text that is not a key of an allowed quality.
    static std::optional<OfflineQuality> fromKey(const QString &key);

    static QList<int> allowedBitRates();
    static QStringList allowedFormats();

    bool isOriginal() const
    {
        return m_bitRateKbps == 0;
    }
    /// 0 for the original file.
    int bitRateKbps() const
    {
        return m_bitRateKbps;
    }
    /// Empty for the original file.
    const QString &format() const
    {
        return m_format;
    }
    /// The text that is stored: "original", or "<format>@<kbit/s>" (for example "mp3@192").
    QString key() const;

    friend bool operator==(const OfflineQuality &, const OfflineQuality &) = default;

private:
    int m_bitRateKbps = 0;
    QString m_format;
};

/// The settings of the offline cache. The class checks the values. The application settings store them.
struct OfflineSettings {
    /// The root folder of the offline files. Empty means the default folder (see effectiveDirectory()).
    QString storageDirectory;
    OfflineQuality quality;
    /// False until the user has chosen the folder on the first run.
    bool storageChosen = false;

    /// The default root folder, inside the data folder of the application.
    static QString defaultDirectory(const QString &dataDirectory);
    /// The folder to use: "storageDirectory", or the default folder when it is empty.
    QString effectiveDirectory(const QString &dataDirectory) const;

    /// The clean form of a folder from the user: an absolute path without "." and ".." and without a "/" at the end.
    /// Return an empty text for an empty text, and for a path that is not absolute.
    static QString cleanDirectory(const QString &path);

    /// The settings from stored values. A directory that is not valid becomes empty, and a quality key that is not valid becomes the original file.
    static OfflineSettings fromStored(const QString &storageDirectory, const QString &qualityKey, bool storageChosen);
};
} // namespace Araeplay
