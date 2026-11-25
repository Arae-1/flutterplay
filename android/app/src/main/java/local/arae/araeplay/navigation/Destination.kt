// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.navigation

import androidx.navigation3.runtime.NavKey
import kotlinx.serialization.Serializable

/** The album lists that the server makes (the rows of the Home screen and the Library screen). */
@Serializable
enum class AlbumListId { RECENT, FREQUENT, NEWEST, RANDOM }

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
    @Serializable data object Settings : Destination

    @Serializable data object Albums : Destination
    @Serializable data object Artists : Destination
    @Serializable data object Songs : Destination
    @Serializable data object Genres : Destination

    /** The albums of one genre. */
    @Serializable data class GenreAlbums(val genre: String) : Destination

    /** An album list that the server makes. */
    @Serializable data class AlbumList(val list: AlbumListId) : Destination

    @Serializable data class AlbumDetail(val id: String) : Destination
    @Serializable data class ArtistDetail(val id: String) : Destination
    @Serializable data class PlaylistDetail(val id: String) : Destination
}
