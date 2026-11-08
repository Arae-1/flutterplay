// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QString>
#include <QStringList>

namespace Araeplay
{
/// The text code of a play queue (DESIGN.md, section "Queue code"). The code holds the song ids in queue order, and nothing else.
///
/// Text form: "araeplay-queue:" + version + ":" + base64url (no padding) of the data.
/// Data: 4 bytes CRC-32 (big endian) of the payload, then qCompress() of the payload.
/// Payload: the song ids as UTF-8 text, one id on each line, with "\n" between the ids.
///
/// All input is untrusted. The decoder never reads more than the limits below allow.
class QueueCode
{
public:
    enum class Error {
        None,
        NotACode, ///< The text is not a queue code.
        NewerVersion, ///< The code has a format version that this application does not know.
        Damaged, ///< The data cannot be read, or the checksum is wrong.
        TooLarge, ///< The code, the data, or the number of songs is above a limit.
        NoSongs, ///< The code holds no song.
        InvalidId, ///< The code holds an id with characters that are not allowed.
        Unreadable, ///< A file cannot be read or written.
    };

    struct Decoded {
        QString name;
        QStringList ids;
        Error error = Error::None;
        bool ok() const
        {
            return error == Error::None;
        }
    };

    static constexpr int kVersion = 1;
    static constexpr int kMaxSongs = 5000;
    /// The most bytes of the decoded data and of the payload.
    static constexpr qsizetype kMaxDataBytes = 1024 * 1024;
    /// The most bytes of a file that is read.
    static constexpr qint64 kMaxFileBytes = 2 * 1024 * 1024;
    static constexpr int kMaxIdLength = 64;
    static constexpr int kMaxNameLength = 256;

    /// True when the id has 1 to kMaxIdLength characters from A-Z, a-z, 0-9, "-", and "_".
    static bool isSafeId(const QString &id);

    /// Make the code of a list of ids. Return an empty text and set "error" when the list is empty, is too long, or holds an id that is not safe.
    static QString encode(const QStringList &ids, Error *error = nullptr);

    /// Make the code of a playlist with its name and song ids.
    static QString encodePlaylist(const QString &name, const QStringList &ids, Error *error = nullptr);

    /// Read a code. The text can have white space (also line breaks in the middle), and quotes or brackets around it.
    static Decoded decode(const QString &text);

    /// Read the text of a file (at most kMaxFileBytes) and decode it. A file that is too large gives TooLarge.
    static Decoded decodeFile(const QString &path);
    /// Write a code to a file as one line of UTF-8 text with a line break at the end. Return false on failure.
    static bool writeFile(const QString &path, const QString &code);

    /// The CRC-32 (the polynomial of zlib and PNG) of the bytes.
    static quint32 crc32(const QByteArray &bytes);
};
} // namespace Araeplay
