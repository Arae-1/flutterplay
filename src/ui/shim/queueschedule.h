// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The clock and the texts of the Rust object QueueSchedule. The rules are in flutterplay_desktop_logic::queue_schedule.

#include <QString>

#include <cstdint>

namespace Flutterplay::Shim
{
/// The current time as milliseconds since the epoch (the local clock).
std::int64_t queueNowEpochMs();
/// The clock time of an instant, in the short format of the locale, for example "21:00".
QString queueClockText(std::int64_t epochMs);
/// The text of the song that plays now.
QString queueNowText();
/// A text with the widest digits of the time formats, to measure the width of the column of the times.
QString queueWidestText();
} // namespace Flutterplay::Shim
