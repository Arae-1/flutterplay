// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The makers of the record values (the gadgets Album, Artist, Song, Genre, and Playlist) for the Rust objects. Each maker takes the
// fields of a record by their property names, and gives the gadget as a QVariant. The shim has no rules: it only copies the values.
#include <QMap>
#include <QString>
#include <QVariant>

#include <cstdint>

namespace Flutterplay::Shim
{
QVariant recordAlbum(const QMap<QString, QVariant> &fields);
QVariant recordArtist(const QMap<QString, QVariant> &fields);
QVariant recordSong(const QMap<QString, QVariant> &fields);
QVariant recordGenre(const QMap<QString, QVariant> &fields);
QVariant recordPlaylist(const QMap<QString, QVariant> &fields);
QVariant recordStreamInfo(const QMap<QString, QVariant> &fields);

/// The local date of a time as "yyyy-MM-dd".
QString dayKey(std::int64_t playedAtMs);

/// The text of a day heading: "Today", "Yesterday", or the date.
QString dayLabel(const QString &dayKey);

/// A Song gadget as a QVariant, including non-Q_PROPERTY ReplayGain fields.
QVariant songVariant(const QMap<QString, QVariant> &fields);
} // namespace Flutterplay::Shim
