// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Araeplay
{
/// The values that the placeholders of a template take.
struct TrackInfo {
    QString title;
    QString artist;
    QString album;
    QString genre;
    int year = 0;
    int trackNumber = 0;
    qint64 durationMs = 0;
};

/// The limits of a text field of Discord, in UTF-16 code units (the "length" of a JavaScript string, which the check of Discord uses).
inline constexpr int kMinFieldLength = 2;
inline constexpr int kMaxFieldLength = 128;

/// The names of the placeholders, without the braces: title, artist, album, year, track, duration, genre, speed.
QStringList placeholderNames();

/// Replace each placeholder of the template, written as {name}, with its value. A name that is not a placeholder stays as it is, with its braces.
/// A value that is not known (a year or a track number of 0, an empty text) gives an empty text.
/// The duration is "m:ss", or "h:mm:ss" from one hour. The speed is "1x", "1.5x", or "0.25x".
QString expandTemplate(const QString &text, const TrackInfo &track, double speed);

/// Make a text fit a text field of Discord. Return a null text when nothing is left after the removal of the spaces at the ends: the field is not sent.
/// Control characters become spaces. A text that is longer than kMaxFieldLength is cut and ends with "…" (no pair of surrogates is split).
/// A text of one character gets a no-break space at its end, because Discord needs at least kMinFieldLength characters.
QString fitFieldText(const QString &text);

/// expandTemplate() and then fitFieldText().
QString renderField(const QString &text, const TrackInfo &track, double speed);
} // namespace Araeplay
