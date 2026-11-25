// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.navigation

import androidx.navigation3.runtime.NavKey
import kotlinx.serialization.Serializable

/** A key of the back stack. The seven tabs of the bottom bar and the More menu are destinations. */
@Serializable
sealed interface Destination : NavKey {
    @Serializable data object Home : Destination
    @Serializable data object Library : Destination
    @Serializable data object Search : Destination
    @Serializable data object Queue : Destination
    @Serializable data object Playlists : Destination
    @Serializable data object Favourites : Destination
    @Serializable data object Settings : Destination
}
