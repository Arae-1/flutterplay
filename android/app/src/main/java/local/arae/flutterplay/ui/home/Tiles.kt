// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.home

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.navigation.AlbumListId
import local.arae.flutterplay.navigation.Destination
import local.arae.flutterplay.ui.common.ScreenMargin
import local.arae.flutterplay.ui.common.ShortcutTile

/** A shortcut of the Home screen and the Library screen. */
enum class Tile(@DrawableRes val icon: Int, @StringRes val label: Int, val destination: Destination) {
    Albums(R.drawable.ic_album, R.string.title_albums, Destination.Albums),
    Artists(R.drawable.ic_person, R.string.title_artists, Destination.Artists),
    Songs(R.drawable.ic_music_note, R.string.title_songs, Destination.Songs),
    Genres(R.drawable.ic_label, R.string.title_genres, Destination.Genres),
    Playlists(R.drawable.ic_playlist_play, R.string.tab_playlists, Destination.Playlists),
    Favourites(R.drawable.ic_favorite, R.string.tab_favourites, Destination.Favourites),
    RecentlyPlayed(R.drawable.ic_history, R.string.section_recently_played, Destination.AlbumList(AlbumListId.RECENT)),
    Random(R.drawable.ic_shuffle, R.string.tile_random, Destination.AlbumList(AlbumListId.RANDOM)),
    Bookmarks(R.drawable.ic_bookmark, R.string.title_bookmarks, Destination.Bookmarks),
    History(R.drawable.ic_history, R.string.title_history, Destination.History),
    Statistics(R.drawable.ic_bar_chart, R.string.title_stats, Destination.Stats),
    Group(R.drawable.ic_group, R.string.group_title, Destination.Group),
    ;

    companion object {
        /** The tiles of Library. They do not depend on the choice of the user (section 7.3). */
        val library = listOf(Albums, Artists, Songs, Genres, Playlists, Favourites, RecentlyPlayed, Random, Bookmarks, History, Statistics, Group)
    }
}

/** A section of the Home screen with a row of albums (ANDROID_DESIGN.md, section 7.2). The order of the entries is the default order. */
enum class HomeSection(val list: AlbumListId, @StringRes val title: Int) {
    RecentlyPlayed(AlbumListId.RECENT, R.string.section_recently_played),
    FrequentlyPlayed(AlbumListId.FREQUENT, R.string.section_frequently_played),
    RandomAlbums(AlbumListId.RANDOM, R.string.section_random_albums),
}

/** The grid of shortcut tiles. */
@Composable
fun TileGrid(tiles: List<Tile>, onOpen: (Destination) -> Unit, modifier: Modifier = Modifier, columns: Int = 3) {
    Column(
        modifier = modifier.fillMaxWidth().padding(horizontal = ScreenMargin),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        for (row in tiles.chunked(columns)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                for (tile in row) {
                    ShortcutTile(
                        icon = tile.icon,
                        label = stringResource(tile.label),
                        onClick = { onOpen(tile.destination) },
                        modifier = Modifier.weight(1f),
                    )
                }
                repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}
