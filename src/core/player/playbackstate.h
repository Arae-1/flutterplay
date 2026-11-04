// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

namespace Araeplay
{
enum class PlaybackState {
    Stopped,
    Loading,
    Playing,
    Paused,
};

/// Return the version of the libmpv client API that the program uses at run time.
/// The high 16 bits are the major version. The low 16 bits are the minor version.
unsigned long mpvClientApiVersion();
} // namespace Araeplay
