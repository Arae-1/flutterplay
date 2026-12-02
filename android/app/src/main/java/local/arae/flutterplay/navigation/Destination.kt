// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.navigation

import androidx.navigation3.runtime.NavKey
import kotlinx.serialization.Serializable

/** The album lists that the server makes (the rows of the Home screen and the Library screen). */
@Serializable
enum class AlbumListId { RECENT, FREQUENT, NEWEST, RANDOM }

/** The pages of Settings (ANDROID_DESIGN.md, section 7.11), in the order of the root list. */
@Serializable
enum class SettingsPage { Appearance, NowPlaying, BottomBar, HomeGrid, Playback, Downloads, Data, Server, About }

/**
 * A key of the back stack. The seven tabs of the bottom bar and the More menu are destinations.
 * The other keys are screens that open above a tab: the lists and the detail screens.
 */
@Serializable
sealed interface Destination : NavKey {
    @Serializable data object Home : Destination
    @Serializable data object Library : Destination
    @Serializable data object Search : Destination
    @Serializable data object Queue : Destination
    @Serializable data object Playlists : Destination
    @Serializable data object Favourites : Destination
    @Serializable data object Downloads : Destination
    @Serializable data object Settings : Destination

    @Serializable data object Albums : Destination
    @Serializable data object Artists : Destination
    @Serializable data object Songs : Destination
    @Serializable data object Genres : Destination
    @Serializable data object Bookmarks : Destination
    @Serializable data object History : Destination
    @Serializable data object Stats : Destination
    @Serializable data object Radio : Destination

    /** The albums of one genre. */
    @Serializable data class GenreAlbums(val genre: String) : Destination

    /** An album list that the server makes. */
    @Serializable data class AlbumList(val list: AlbumListId) : Destination

    /** A page of Settings. It opens above [Settings], so it has no bottom bar. */
    @Serializable data class SettingsDetail(val page: SettingsPage) : Destination

    /** The graphic equalizer screen, opened from Playback settings or the player overflow sheet. */
    @Serializable data object Equalizer : Destination

    /** The visualiser customisation screen, opened from Now Playing settings. */
    @Serializable data object Visualiser : Destination

    /** The group listening screen, opened from the player overflow sheet, group chip, or queue banner. */
    @Serializable data object Group : Destination

    @Serializable data class AlbumDetail(val id: String) : Destination
    @Serializable data class ArtistDetail(val id: String) : Destination
    @Serializable data class PlaylistDetail(val id: String) : Destination
}
