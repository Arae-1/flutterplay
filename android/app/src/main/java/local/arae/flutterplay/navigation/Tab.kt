// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.navigation

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.navigation3.runtime.NavKey
import local.arae.flutterplay.R

/** A tab that the bottom bar or the More menu can show. */
enum class Tab(
    val destination: Destination,
    @StringRes val label: Int,
    @DrawableRes val icon: Int,
    /** False for a screen that covers the bottom bar and the pill. */
    val showsBar: Boolean = true,
) {
    Home(Destination.Home, R.string.tab_home, R.drawable.ic_home),
    Library(Destination.Library, R.string.tab_library, R.drawable.ic_library_music),
    Search(Destination.Search, R.string.tab_search, R.drawable.ic_search),
    Queue(Destination.Queue, R.string.tab_queue, R.drawable.ic_queue_music),
    Playlists(Destination.Playlists, R.string.tab_playlists, R.drawable.ic_playlist_play),
    Favourites(Destination.Favourites, R.string.tab_favourites, R.drawable.ic_favorite),
    Downloads(Destination.Downloads, R.string.tab_downloads, R.drawable.ic_download),
    Settings(Destination.Settings, R.string.tab_settings, R.drawable.ic_settings, showsBar = false),
    Group(Destination.Group, R.string.group_title, R.drawable.ic_group, showsBar = false),
    ;

    companion object {
        /** The tab of a destination, or `null` for a screen that opens above a tab. */
        fun ofDestination(destination: Destination): Tab? = entries.firstOrNull { it.destination == destination }

        /** The tab that a back stack shows: the last tab key of the stack. A list or a detail screen belongs to the tab below it. */
        fun ofStack(stack: List<NavKey>): Tab =
            stack.asReversed().firstNotNullOfOrNull { (it as? Destination)?.let(::ofDestination) } ?: Home
    }
}
