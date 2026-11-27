// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The translated texts of the equalizer and of the ReplayGain modes, for the Rust objects Equalizer and ReplayGain. The texts and their
// contexts are the ones of the C++ classes (src/ui/glue/equalizer.cpp and replaygain.cpp). They hold no logic.
#include <QString>
#include <QStringList>
#include <QVariant>

namespace Flutterplay::Shim
{
/// The translated name of a built-in equalizer preset. The id itself for an id that is not a built-in preset.
QString equalizerPresetTitle(const QString &id);

/// The names of the ten bands (centre frequencies), from the lowest band to the highest band.
QStringList equalizerBandLabels();

/// The translated name of a ReplayGain mode by its number (0 off, 1 track, 2 album, 3 auto). Empty for another number.
QString replayGainModeName(int mode);

/// An entry of the list of presets: a map with "id", "name" (translated), and "builtIn".
QVariant equalizerPresetEntry(const QString &id, const QString &name, bool builtIn);

/// An entry of the list of ReplayGain modes: a map with "value" (the number) and "name" (translated).
QVariant replayGainModeEntry(int mode);
} // namespace Flutterplay::Shim
