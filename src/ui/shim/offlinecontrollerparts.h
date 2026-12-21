// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The texts and the size format of the Rust object OfflineController (QML name Offline) and of its pin list. The rules are in
// flutterplay_desktop_logic::offline and flutterplay_desktop_logic::offline_pins. The functions here only translate and format.
// The functions are in offlinecontrollerparts.cpp. The stored settings have their own header (offlinesettingsstore.h).

#include <QString>

#include <cstdint>

namespace Flutterplay::Shim
{
/// The size as a translated text, for example "1.2 GiB" (KFormat).
QString formatBytes(std::int64_t bytes);

/// The translated name of a kind of item: 0 Song, 1 Album, 2 Playlist (the value of PinKind).
QString kindText(std::uint8_t kind);
/// "%1 song" or "%1 songs" (the plural follows the number).
QString songCountText(std::int32_t songs);
/// "%2 of %1 song" or "%2 of %1 songs": the playable songs of all songs (the plural follows the number of all songs).
QString readyOfText(std::int32_t playable, std::int32_t all);
/// "%1 failed".
QString failedText(std::int32_t count);
/// "%1 not on the server any more".
QString missingText(std::int32_t count);
/// The tooltip of an item state: 0 NotPinned (empty), 1 Waiting, 2 Downloading, 3 Ready, 4 Failed. For Failed, "reason" is the
/// translated reason of the song (empty when the song has no reason).
QString stateTipText(std::uint8_t state, const QString &reason);
/// "“%1” cannot be made available offline: %2".
QString pinFailedText(const QString &name, const QString &reason);
/// The message of a pin in offline mode: "This is not possible in offline mode.".
QString offlineGuardText();
/// "%1 song is queued for a new download." and its plural form.
QString redownloadQueuedText(std::int32_t count);
/// "All songs have this quality already.".
QString redownloadNothingText();
/// "The library cache failed.".
QString redownloadFailedText();
/// "Saved to Downloads" or "Saved %1 song(s) to Downloads" (optionally with failed count).
QString exportSavedText(std::int32_t saved, std::int32_t failed);
/// "Download failed" or "Download failed: %1".
QString exportFailedText(const QString &reason);
} // namespace Flutterplay::Shim
