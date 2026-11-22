// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/offlineparts.h"

#include "araeplay_desktop/src/offline.cxxqt.h"

namespace Araeplay::Shim
{
Rust::OfflinePinsModel *makeOfflinePinsModel(Rust::OfflineController *parent)
{
    auto *model = new Rust::OfflinePinsModel();
    model->setParent(parent);
    return model;
}
} // namespace Araeplay::Shim
