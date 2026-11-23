// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/playback.h"

#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/playback_controller.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/playback_modes.cxxqt.h"
#include "araeplay_desktop/src/equalizer.cxxqt.h"
#include "araeplay_desktop/src/replay_gain.cxxqt.h"
#include "araeplay_desktop/src/song_links.cxxqt.h"
#include "araeplay_desktop/src/queue_schedule.cxxqt.h"
#include "araeplay_desktop/src/queue_sharing.cxxqt.h"
#include "araeplay_desktop/src/group_playback.cxxqt.h"

#include "core/api/records.h"

// A cxx-qt object with Initialize has no constructor with a parent, so the parent is set after the make. Each maker also gives the object
// the forwarder of its commands (the Rust side of the playback object) and, where the object takes updates, starts to take them.
namespace Araeplay::Shim
{
Rust::PlaybackModes *makePlaybackModes(Rust::Playback *parent)
{
    auto *part = new Rust::PlaybackModes();
    part->setParent(parent);
    part->setCommandForwarder();
    part->followUpdates();
    return part;
}

Rust::PlayQueueModel *makePlayQueueModel(Rust::Playback *parent, Rust::PlaybackModes *modes, Rust::PlaybackController *controller)
{
    auto *part = new Rust::PlayQueueModel();
    part->setParent(parent);
    part->setModes(modes);
    part->setCommandForwarder();
    part->followUpdates();
    // The controller and the queue show the repeat mode, the shuffle switch, the current row and the current song at once, as the
    // C++ classes do. The connections are direct, so the change is in place when the call returns.
    QObject::connect(controller, &Rust::PlaybackController::repeatRequested, part, &Rust::PlayQueueModel::showRepeat);
    QObject::connect(controller, &Rust::PlaybackController::shuffleRequested, part, &Rust::PlayQueueModel::showShuffle);
    QObject::connect(parent, &Rust::Playback::playRequested, part, [part](int row, const QVariant &) { part->showCurrentIndex(row); });
    QObject::connect(parent, &Rust::Playback::playRequested, controller, [controller](int, const QVariant &song) { controller->offerCurrentSong(song); });
    QObject::connect(part, &Rust::PlayQueueModel::currentSongOffered, controller, &Rust::PlaybackController::offerCurrentSong);
    return part;
}

Rust::PlaybackController *makePlaybackController(Rust::Playback *parent)
{
    auto *part = new Rust::PlaybackController();
    part->setParent(parent);
    part->setCommandForwarder();
    part->followUpdates();
    return part;
}

Rust::Equalizer *makeEqualizer(Rust::Playback *parent)
{
    auto *part = new Rust::Equalizer();
    part->setParent(parent);
    return part;
}

Rust::ReplayGain *makeReplayGain(Rust::Playback *parent)
{
    auto *part = new Rust::ReplayGain();
    part->setParent(parent);
    return part;
}

Rust::QueueSchedule *makeQueueSchedule(Rust::Playback *parent)
{
    auto *schedule = new Rust::QueueSchedule();
    schedule->setParent(parent);
    return schedule;
}

Rust::QueueSharing *makeQueueSharing(Rust::Playback *parent)
{
    auto *sharing = new Rust::QueueSharing();
    sharing->setParent(parent);
    return sharing;
}

Rust::GroupPlayback *makeGroupPlayback(Rust::Playback *parent)
{
    auto *group = new Rust::GroupPlayback();
    group->setParent(parent);
    return group;
}

Rust::SongLinks *makeSongLinks(Rust::Playback *parent, Rust::PlaybackController *controller)
{
    auto *links = new Rust::SongLinks();
    links->setParent(parent);
    // The links read the song of the controller each time the song changes, as the C++ class does.
    const auto follow = [links, controller]() {
        const bool hasSong = controller->hasSongValue();
        const Song song = hasSong ? controller->currentSongValue().value<Song>() : Song();
        links->applySong(hasSong, song.id, song.artistId, song.albumId, song.isRadio());
    };
    QObject::connect(controller, &Rust::PlaybackController::currentSongInfoChanged, links, follow);
    follow();
    return links;
}

} // namespace Araeplay::Shim
