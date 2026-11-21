// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The make of the parts of the Rust object Backend. cxx-qt cannot make a QObject from Rust, so Rust calls these three functions.
// The header only declares them. The classes come from the header that cxx-qt writes (see backendparts.cpp).
namespace Araeplay
{
class Backend;
namespace Rust
{
class LibraryService;
class OfflineMode;
class WriteQueue;
} // namespace Rust

namespace Shim
{
Rust::LibraryService *makeLibraryService(Backend *parent);
Rust::OfflineMode *makeOfflineMode(Backend *parent);
Rust::WriteQueue *makeWriteQueue(Backend *parent);
} // namespace Shim
} // namespace Araeplay
