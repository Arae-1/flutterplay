// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The texts of the Rust object QueueSharing (the msgids and the contexts of queuesharing.cpp). The rules are in
// flutterplay_desktop_logic::queue_sharing. The error texts of a code are in playlists.h (queueCodeErrorText).

#include <QString>

namespace Flutterplay::Shim
{
/// The summary of the songs of a code, for example "12 songs · 0:45:10". The duration is the text of the total length.
QString queueSharingSummaryText(int songs, const QString &duration);
/// The notice of the songs that the server does not have, for example "3 songs are not available on this server." Empty for zero.
QString queueSharingMissingText(int count);
/// The message after songs are added: the count and, when some are missing, the count of the missing songs.
QString queueSharingAddedText(int added, int notAvailable);
/// The text when the queue is too large to share.
QString queueSharingTooManyText();
/// The text when the queue cannot be shared (it is empty, or the code cannot be made).
QString queueSharingCannotShareText();
/// The text when a file cannot be written.
QString queueSharingFileWriteText();
/// The text when the songs cannot be looked up, because no server is set up.
QString queueSharingNoServerText();
/// The text when the server did not answer the lookup.
QString queueSharingServerFailedText();
} // namespace Flutterplay::Shim
