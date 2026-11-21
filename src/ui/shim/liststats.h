// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Small parts of the statistics page that Rust cannot do: the local calendar (the start of a period), the translated texts, and the
// makers of the gadgets of the statistics (TopArtistStat, TopAlbumStat, TopSongStat, DailyPlayCount). They hold no logic.
#include "core/library/listeningstatsstore.h"

#include <cstdint>

#include <QString>
#include <QVariant>
#include <QVariantMap>

namespace Araeplay::Shim
{
/// The start of a period of `days` days that ends at `nowMs` (milliseconds since 1 January 1970). The first day is `days - 1` days
/// before the local day of `nowMs`, at local midnight.
std::int64_t periodSince(std::int64_t nowMs, int days);

/// The text of a listening duration: "0 min", "45 s", "15 min", "2 h", or "2 h 25 min".
QString formatListeningTime(std::int64_t durationMs);

/// The gadgets of the statistics. The fields are the members of the gadget, by their names.
QVariant topArtistStat(const QVariantMap &fields);
QVariant topAlbumStat(const QVariantMap &fields);
QVariant topSongStat(const QVariantMap &fields);
QVariant dailyPlayCount(const QVariantMap &fields);
} // namespace Araeplay::Shim
