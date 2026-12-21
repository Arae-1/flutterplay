// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The C++ parts of the Rust object Playlists. The rules are in flutterplay_desktop_logic::playlists. The functions give the texts of the
// events (the msgids of playlists.cpp, the same contexts), the clipboard, and the id of a song value. The texts of the export errors
// repeat the msgids of QueueSharing::errorText, so the catalog stays the same.

#include <QString>
#include <QUrl>
#include <QVariant>

namespace Flutterplay::Shim
{
/// The id of a Song value or of a map with an "id" key. Empty for another value.
QString playlistSongId(const QVariant &value);
/// The text of an export error. `code` is the number of the Rust enum QueueCodeError: 0 NotACode, 1 NewerVersion, 2 Damaged,
/// 3 TooLarge, 4 NoSongs, 5 InvalidId, 6 Unreadable.
QString queueCodeErrorText(int code);
QString playlistCreatedText(const QString &name);
QString playlistRenamedText(const QString &name);
QString smartPlaylistUpdatedText(const QString &name);
QString playlistSharedText();
QString playlistPrivateText();
QString playlistDeletedText(const QString &name);
QString songsAddedText(int count, const QString &name);
QString songRemovedText(const QString &name);
QString playlistCodeCopiedText();
QString playlistSavedText();
QString fileCannotBeWrittenText();
/// Give the text to the clipboard of the application.
void copyToClipboard(const QString &text);
/// The local path of a file URL, or an empty text for another URL.
QString localPathOf(const QUrl &url);
} // namespace Flutterplay::Shim
