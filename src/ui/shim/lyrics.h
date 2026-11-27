// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The C++ parts of the Rust object LyricsController (QML name Lyrics). The header only declares them. The makers and the cast
// are in lyricsparts.cpp, which the crate flutterplay_desktop compiles, because they need the headers that cxx-qt writes.

class QAbstractItemModel;

namespace Flutterplay
{
namespace Rust
{
class LyricsController;
class LyricsModel;
} // namespace Rust

namespace Shim
{
/// The model of the lines, made as a child of the controller. Rust calls it once, in the constructor of the controller.
Rust::LyricsModel *makeLyricsModel(Rust::LyricsController *parent);
/// The model of the lines as the base class that the property of QML has.
QAbstractItemModel *asItemModel(Rust::LyricsModel *model);
} // namespace Shim
} // namespace Flutterplay
