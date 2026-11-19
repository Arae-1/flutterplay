// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QList>
#include <QString>

namespace Araeplay
{
/// The address of an artist on MusicBrainz for an id. Empty when the id is empty. The id must be one that the parser has checked.
inline QString musicBrainzArtistUrl(const QString &musicBrainzId)
{
    return musicBrainzId.isEmpty() ? QString() : QStringLiteral("https://musicbrainz.org/artist/") + musicBrainzId;
}

/// What the server knows about an artist (getArtistInfo2). Navidrome may fetch this from outside services, so the application asks
/// only when the user turned on "Show artist info".
struct ArtistInfo {
    /// The biography as plain text. The server sends HTML, and the parser removes the tags (see plainTextFromHtml()).
    QString biography;
    /// The page of the artist on Last.fm. An address with the scheme http or https, or empty. The server sends the address and the parser checks it.
    QString lastFmUrl;
    /// The MusicBrainz id of the artist (a UUID), or empty. The parser checks the form.
    QString musicBrainzId;
    /// The artists that are like this artist, in the order of the server. The server gives only artists that its library has.
    QList<Artist> similarArtists;

    /// True when the server has no information at all.
    bool isEmpty() const
    {
        return biography.isEmpty() && lastFmUrl.isEmpty() && musicBrainzId.isEmpty() && similarArtists.isEmpty();
    }

    /// The address of the artist on MusicBrainz. Empty when there is no id.
    QString musicBrainzUrl() const
    {
        return musicBrainzArtistUrl(musicBrainzId);
    }
};
} // namespace Araeplay
