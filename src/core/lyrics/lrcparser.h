// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QList>
#include <QString>

namespace Araeplay
{
/// Parse synchronized lyrics in LRC format. A line has one or more time stamps like "[mm:ss.xx]", "[mm:ss.xxx]", or "[mm:ss]"
/// and then the text. Inline word time stamps like "<mm:ss.xx>", "<mm:ss.xxx>", or "<mm:ss>" fill "cues" and are removed from "text".
/// A line with a time stamp and no text is a line with empty text (a gap). Tag lines like "[ar:Name]" are
/// ignored, except "[offset:+ms]": a positive offset makes all lines and cues appear sooner (the standard meaning), so the offset is
/// subtracted from each start and end. A time never goes below 0. The result is sorted by time. A text without time stamps gives no lines.
QList<LyricLine> parseLrc(const QString &lrcText);

/// Split plain text into lines of unsynced lyrics. Line breaks of all kinds count. Empty lines stay as lines with empty text.
/// The empty lines at the start and at the end are removed. A text with only white space gives no lines.
QList<LyricLine> splitPlainLyrics(const QString &text);
} // namespace Araeplay
