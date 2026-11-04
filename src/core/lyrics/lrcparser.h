// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QList>
#include <QString>

namespace Araeplay
{
struct LyricLine {
    qint64 startMs = 0;
    QString text;

    friend bool operator==(const LyricLine &, const LyricLine &) = default;
};

/// Parse synchronized lyrics in LRC format. A line has one or more time stamps like "[mm:ss.xx]"
/// and then the text. Tag lines like "[ar:Name]" are ignored. The result is sorted by time.
QList<LyricLine> parseLrc(const QString &lrcText);
} // namespace Araeplay
