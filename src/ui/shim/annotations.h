// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The C++ parts of the Rust object Annotations. The rules are in flutterplay_desktop_logic::annotations. The functions only read a Song,
// an Album, or an Artist value of a QVariant, and make the texts of the errors (the msgids of annotations.cpp).

#include <QString>
#include <QVariant>

namespace Flutterplay::Shim
{
/// The kind of the item of the value: 0 for a Song, 1 for an Album, 2 for an Artist, and -1 for another value.
int markKindOf(const QVariant &item);
/// The id of the item, or an empty text.
QString markIdOf(const QVariant &item);
/// The name of the item (the title of a song), or an empty text.
QString markNameOf(const QVariant &item);
/// True when the item can take a mark: a song (not a radio station), an album, or an artist with an id.
bool markItemValid(const QVariant &item);

/// The text of a star or an unstar that the server refused. `reason` is the text of the error.
QString starFailedText(bool starred, const QString &name, const QString &reason);
/// The text of a rating that the server refused. `reason` is the text of the error.
QString ratingFailedText(const QString &name, const QString &reason);
} // namespace Flutterplay::Shim
