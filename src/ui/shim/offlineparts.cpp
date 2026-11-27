// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/offlineparts.h"

#include "flutterplay_desktop/src/offline.cxxqt.h"

namespace Flutterplay::Shim
{
Rust::OfflinePinsModel *makeOfflinePinsModel(Rust::OfflineController *parent)
{
    auto *model = new Rust::OfflinePinsModel();
    model->setParent(parent);
    return model;
}
} // namespace Flutterplay::Shim
