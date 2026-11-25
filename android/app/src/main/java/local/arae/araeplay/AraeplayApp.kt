// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.navigation3.ui.NavDisplay
import local.arae.araeplay.navigation.BottomBar
import local.arae.araeplay.navigation.Destination
import local.arae.araeplay.navigation.Tab
import local.arae.araeplay.ui.player.NowPlayingPill
import local.arae.araeplay.ui.screens.EmptyScreen
import local.arae.araeplay.ui.theme.AraeplayTheme

/**
 * The shell of the app: the screens of the tabs, the bottom bar, and the pill.
 * The tab choice of the user (Settings, Bottom bar) arrives with milestone A7. Until then the bar has the default tabs.
 */
@Composable
fun AraeplayApp(input: ShellInput) {
    AraeplayTheme(input.theme) {
        val backStack = rememberNavBackStack(Destination.Home)
        val current = Tab.of(backStack.last() as Destination)
        val barTabs = Tab.defaultBar
        val hiddenTabs = Tab.entries - barTabs.toSet()

        Box(modifier = Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface)) {
            NavDisplay(
                backStack = backStack,
                onBack = { backStack.removeLastOrNull() },
                entryProvider = entryProvider<NavKey> {
                    Tab.entries.forEach { tab -> entry(tab.destination) { EmptyScreen(tab.label) } }
                },
            )
            if (current.showsBar) {
                Column(modifier = Modifier.align(Alignment.BottomCenter)) {
                    input.pill?.let { pill ->
                        // The playback commands arrive with milestone A5. The keys do nothing until then.
                        NowPlayingPill(
                            state = pill,
                            onOpen = {},
                            onPrevious = {},
                            onPlayPause = {},
                            onNext = {},
                            onFavourite = {},
                            modifier = Modifier.padding(horizontal = 8.dp),
                        )
                        Spacer(Modifier.height(8.dp))
                    }
                    BottomBar(
                        tabs = barTabs,
                        hidden = hiddenTabs,
                        selected = current,
                        onSelect = { tab -> backStack.selectTab(tab.destination) },
                    )
                    Spacer(Modifier.navigationBarsPadding())
                }
            }
        }
    }
}

/** Show a tab. The tabs have one level: the stack holds Home and the tab above it. */
private fun MutableList<NavKey>.selectTab(destination: Destination) {
    if (last() == destination) return
    clear()
    add(Destination.Home)
    if (destination != Destination.Home) add(destination)
}
