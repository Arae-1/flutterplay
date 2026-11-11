// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QMetaType>
#include <QString>

namespace Araeplay
{
/// The reason that the file of a song could not be made. It is a code and not a text, so the user interface can translate it.
///
/// The database keeps the key text (see key()). A text that is not a key, for example from an older version, reads as Unknown.
/// The value never holds the address of a request or a login token.
class OfflineError
{
public:
    enum class Code {
        None, ///< No error.
        Unknown,
        DiskFull, ///< The disk has no more space.
        WriteError, ///< A write or a rename of the file failed.
        HttpError, ///< The server answered with an HTTP status of 400 or more. The status is in status().
        ServerError, ///< The server answered with an error document in place of the file.
        RefusedBody, ///< The answer is not an audio file.
        TooSmall, ///< The file has too few bytes for an audio file.
        Network, ///< The connection failed or stopped.
        Truncated, ///< The transfer ended before the end of the file.
        Cancelled, ///< The user cancelled the download.
        NotInLibrary, ///< The library cache has no row for the song.
        Database, ///< The library cache failed.
    };

    OfflineError() = default;
    explicit OfflineError(Code code, int status = 0)
        : m_code(code)
        , m_status(code == Code::HttpError ? status : 0)
    {
    }

    /// Read the text of key(). An empty text is no error. Any other text that is not a key is Unknown.
    static OfflineError fromKey(const QString &key);

    Code code() const
    {
        return m_code;
    }
    /// The HTTP status of the code HttpError. 0 for the other codes.
    int status() const
    {
        return m_status;
    }
    bool isNone() const
    {
        return m_code == Code::None;
    }
    /// The text that is stored: empty for no error, else a key such as "disk-full", or "http-error:503" with a status.
    QString key() const;

    friend bool operator==(const OfflineError &, const OfflineError &) = default;

private:
    Code m_code = Code::None;
    int m_status = 0;
};

/// Why a pin failed. It is a code and not a text, so the user interface can translate it.
enum class PinError {
    None, ///< The pin is stored.
    NoServer, ///< No client is set.
    Busy, ///< The same pin is being stored now.
    Unreachable, ///< A lost connection, a refused login, or the offline mode.
    NotFound, ///< The server does not have the item (API error 70).
    ServerError, ///< Another answer of the server.
    Database, ///< The library cache failed.
};

/// Why a move of the folder did not start or failed. It is a code and not a text, so the user interface can translate it.
enum class StorageMoveError {
    None, ///< No error. Also the value of a move that the user cancelled.
    NotAbsolute, ///< The path is empty or not absolute.
    SameFolder,
    Nested, ///< One folder is inside the other.
    NotUsable, ///< The folder cannot be used: it cannot be created, or the application cannot write to it.
    CopyFailed, ///< The copy failed. The old folder is still in use.
    OldNotRemoved, ///< The move worked. Some files of the old folder could not be removed.
};
} // namespace Araeplay

Q_DECLARE_METATYPE(Araeplay::PinError)
Q_DECLARE_METATYPE(Araeplay::StorageMoveError)
