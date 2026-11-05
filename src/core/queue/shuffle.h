// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/queue/playbackmodes.h"

#include <QList>
#include <QRandomGenerator>

namespace Araeplay
{
/// The weight of a song for the weighted shuffle. It is always more than zero.
/// A rating from 1 to 5 and a star raise it. Each play lowers it, with a logarithm, so that a song
/// with a long history does not vanish.
double shuffleWeight(const Song &song);

/// Put the songs in a random order. The result holds each index of "songs" once. The first index of the
/// result is the first song to play. The style selects how the order is random (see PlaybackModes).
/// For the style ShuffleByAlbum, the songs of an album play in the order of disc and track. The songs
/// without an album id each form an album of their own.
QList<int> shuffledOrder(const QList<Song> &songs, PlaybackModes::ShuffleStyle style, QRandomGenerator &random);
} // namespace Araeplay
