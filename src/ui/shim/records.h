// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The makers of the record values (the gadgets Album, Artist, Song, Genre, and Playlist) for the Rust objects. Each maker takes the
// fields of a record by their property names, and gives the gadget as a QVariant. The shim has no rules: it only copies the values.
#include <QMap>
#include <QString>
#include <QVariant>

namespace Araeplay::Shim
{
QVariant recordAlbum(const QMap<QString, QVariant> &fields);
QVariant recordArtist(const QMap<QString, QVariant> &fields);
QVariant recordSong(const QMap<QString, QVariant> &fields);
QVariant recordGenre(const QMap<QString, QVariant> &fields);
QVariant recordPlaylist(const QMap<QString, QVariant> &fields);
QVariant recordStreamInfo(const QMap<QString, QVariant> &fields);
} // namespace Araeplay::Shim
