// SPDX-License-Identifier: GPL-3.0-or-later
// The parser is in the Rust crate araeplay_lyrics (rust/crates/araeplay-lyrics). This file converts between Qt types and the types of the crate.
#include "core/lyrics/lrcparser.h"

#include "araeplay_lyrics/src/lib.cxx.h"

#include <QByteArray>

namespace Araeplay
{
namespace
{
QString fromRust(const rust::String &text)
{
    return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size()));
}

QList<LyricLine> fromRust(const rust::Vec<araeplay::lyrics::LyricLine> &rustLines)
{
    QList<LyricLine> lines;
    lines.reserve(static_cast<qsizetype>(rustLines.size()));
    for (const araeplay::lyrics::LyricLine &rustLine : rustLines) {
        QList<LyricCue> cues;
        cues.reserve(static_cast<qsizetype>(rustLine.cues.size()));
        for (const araeplay::lyrics::LyricCue &rustCue : rustLine.cues) {
            cues.append({rustCue.start_ms, rustCue.end_ms, fromRust(rustCue.text)});
        }
        lines.append({rustLine.start_ms, fromRust(rustLine.text), std::move(cues)});
    }
    return lines;
}

rust::Str toRust(const QByteArray &utf8)
{
    return rust::Str(utf8.constData(), static_cast<size_t>(utf8.size()));
}
} // namespace

QList<LyricLine> parseLrc(const QString &lrcText)
{
    const QByteArray utf8 = lrcText.toUtf8();
    return fromRust(araeplay::lyrics::parse_lrc(toRust(utf8)));
}

QList<LyricLine> splitPlainLyrics(const QString &text)
{
    const QByteArray utf8 = text.toUtf8();
    return fromRust(araeplay::lyrics::split_plain_lyrics(toRust(utf8)));
}
} // namespace Araeplay
