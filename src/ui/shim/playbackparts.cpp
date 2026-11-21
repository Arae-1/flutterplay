// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/playback.h"

#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/playback_controller.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/playback_modes.cxxqt.h"
#include "araeplay_desktop/src/equalizer.cxxqt.h"
#include "araeplay_desktop/src/replay_gain.cxxqt.h"

// A cxx-qt object with Initialize has no constructor with a parent, so the parent is set after the make. Each maker also gives the object
// the forwarder of its commands (the Rust side of the playback object) and, where the object takes updates, starts to take them.
namespace Araeplay::Shim
{
Rust::PlaybackModes *makePlaybackModes(Rust::Playback *parent)
{
    auto *part = new Rust::PlaybackModes();
    part->setParent(parent);
    part->setCommandForwarder();
    return part;
}

Rust::PlayQueueModel *makePlayQueueModel(Rust::Playback *parent, Rust::PlaybackModes *modes)
{
    auto *part = new Rust::PlayQueueModel();
    part->setParent(parent);
    part->setModes(modes);
    part->setCommandForwarder();
    part->followUpdates();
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

bool queueShuffles(const Rust::PlayQueueModel *queue)
{
    return queue && queue->property("shuffle").toBool();
}

int shuffleStyleOf(const Rust::PlaybackModes *modes)
{
    return modes ? modes->property("shuffleStyle").toInt() : 0;
}
} // namespace Araeplay::Shim
