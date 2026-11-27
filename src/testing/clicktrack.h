// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Flutterplay
{
/// Write a WAV test file with 16 bit mono samples at 8000 Hz.
/// The file has a short click at the start of each second and silence between the clicks.
/// Tests and the sync test tool use it as a known audio source that mpv can seek in.
/// @return false on failure. The error text is then in @p error.
bool writeClickTrack(const QString &path, int seconds, QString *error = nullptr);
} // namespace Flutterplay
