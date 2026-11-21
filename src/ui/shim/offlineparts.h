// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The make of the list of the pins of the Rust object OfflineController. cxx-qt cannot make a QObject from Rust, so Rust calls this
// function. The header only declares it. The classes come from the header that cxx-qt writes (see offlineparts.cpp).
namespace Araeplay::Rust
{
class OfflineController;
class OfflinePinsModel;
} // namespace Araeplay::Rust

namespace Araeplay::Shim
{
Rust::OfflinePinsModel *makeOfflinePinsModel(Rust::OfflineController *parent);
} // namespace Araeplay::Shim
