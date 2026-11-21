// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/lyrics.h"

#include "araeplay_desktop/src/lyrics.cxxqt.h"

// A cxx-qt object has no constructor with a parent, so the parent is set after the make, as the playback makers do.
namespace Araeplay::Shim
{
Rust::LyricsModel *makeLyricsModel(Rust::LyricsController *parent)
{
    auto *model = new Rust::LyricsModel();
    model->setParent(parent);
    return model;
}

QAbstractItemModel *asItemModel(Rust::LyricsModel *model)
{
    return model;
}
} // namespace Araeplay::Shim
