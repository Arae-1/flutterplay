// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/backendparts.h"

#include "araeplay_desktop/src/backend.cxxqt.h"

// A cxx-qt object with Initialize has no constructor with a parent, so the parent is set after the make.
namespace Araeplay::Shim
{
Rust::LibraryService *makeLibraryService(Backend *parent)
{
    auto *part = new Rust::LibraryService();
    part->setParent(parent);
    return part;
}

Rust::OfflineMode *makeOfflineMode(Backend *parent)
{
    auto *part = new Rust::OfflineMode();
    part->setParent(parent);
    return part;
}

Rust::WriteQueue *makeWriteQueue(Backend *parent)
{
    auto *part = new Rust::WriteQueue();
    part->setParent(parent);
    return part;
}
} // namespace Araeplay::Shim
