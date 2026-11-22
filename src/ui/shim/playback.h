// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The C++ parts of the Rust object Playback (QML name Player). The header only declares them. The makers (playbackparts.cpp) are compiled
// with the crate araeplay_desktop, because they need the headers that cxx-qt writes. The other functions are in playback.cpp.
//
// The shim has no logic of the playback: the rules are in araeplay_desktop_logic::playback. The texts are the texts of playback.cpp
// (same msgids and contexts).

#include <QMap>
#include <QObject>
#include <QString>
#include <QVariant>

#include <QtCore/qmetatype.h>

namespace Araeplay
{
class Playback;
namespace Rust
{
class Playback;
class GroupPlayback;
class PlaybackController;
class PlayQueueModel;
class PlaybackModes;
class Equalizer;
class ReplayGain;
class SongLinks;
class QueueSchedule;
class QueueSharing;
} // namespace Rust

namespace Shim
{
/// The children of the Rust Playback. cxx-qt cannot make a QObject from Rust, so Rust calls these makers with its own object as the parent.
/// Each maker sets the command forwarder of its object. The modes and the queue take the updates of the core (playbackparts.cpp).
Rust::PlaybackModes *makePlaybackModes(Rust::Playback *parent);
Rust::PlayQueueModel *makePlayQueueModel(Rust::Playback *parent, Rust::PlaybackModes *modes);
Rust::PlaybackController *makePlaybackController(Rust::Playback *parent);
/// The equalizer and the ReplayGain options of the player (their own forwarders; they take no updates from the playback object).
Rust::Equalizer *makeEqualizer(Rust::Playback *parent);
Rust::ReplayGain *makeReplayGain(Rust::Playback *parent);
/// The links of the current song. The object follows the song changes of the controller.
Rust::SongLinks *makeSongLinks(Rust::Playback *parent, Rust::PlaybackController *controller);
/// The times of the queue and the sharing of the queue. Both read the core updates themselves; the makers only set the parent.
Rust::QueueSchedule *makeQueueSchedule(Rust::Playback *parent);
Rust::QueueSharing *makeQueueSharing(Rust::Playback *parent);
/// The group of the playback object. It makes its models and its browser, and it takes the updates of the core by itself.
Rust::GroupPlayback *makeGroupPlayback(Rust::Playback *parent);

/// True when the value is a Song (a gadget of the library, or of a group).
bool isSong(const QVariant &value);
/// The id of a Song value, or an empty text.
QString songId(const QVariant &value);
/// The fields of a Song value under the names of the gadget properties. An empty map when the value is not a Song.
void songFieldsOf(const QVariant &value, QMap<QString, QVariant> &fields);
/// The keys of a list (C++ songQueryFromList): "albumId", "artistId", "genre", "playlistId", "starredOnly", "sortField",
/// "sortDescending", and "sortIsSpec" (true when the value of "sort" is a SortSpec, else the text is the field).
void listKeysOf(const QMap<QString, QVariant> &list, QMap<QString, QVariant> &keys);

/// The text of the error of a song that cannot play. "detail" fills the place %1.
QString cannotPlayText(const QString &detail);
/// The offline notice for songs that were skipped.
QString offlineSkippedText(int count);
/// The offline notice when no song of the queue can play.
QString noSongCanPlayText();
/// The message when the server has no similar song.
QString noSimilarSongsText();
/// The message for a request that needs the server in offline mode.
QString notAvailableOfflineText();
/// The message when a request for similar songs fails. "detail" is the text of the error.
QString similarSongsFailedText(const QString &detail);

/// The step of the trace of the start when the bar shows the new song. "bar" holds the item of the bar (a QObject; another value does nothing).
void traceBarUpdated(const QVariant &bar);
/// The step of the trace of the start when the cover of the bar is shown.
void traceCoverShown();
/// Quit the application (QCoreApplication::quit).
void quitApplication();
} // namespace Shim
} // namespace Araeplay
