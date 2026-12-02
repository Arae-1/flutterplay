// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import android.text.format.Formatter
import androidx.annotation.DrawableRes
import androidx.compose.ui.platform.LocalContext
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import local.arae.flutterplay.R
import local.arae.flutterplay.core.SessionView
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.navigation.SettingsPage as Page
import local.arae.flutterplay.ui.common.LocalCore
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.ScreenMargin

@StringRes
private fun Page.title(): Int = when (this) {
    Page.Appearance -> R.string.settings_appearance
    Page.NowPlaying -> R.string.settings_now_playing
    Page.BottomBar -> R.string.settings_bottom_bar
    Page.HomeGrid -> R.string.settings_home_grid
    Page.Playback -> R.string.settings_playback
    Page.Downloads -> R.string.settings_downloads
    Page.Data -> R.string.settings_data
    Page.Server -> R.string.settings_server
    Page.About -> R.string.settings_about
}

@StringRes
private fun Page.summary(): Int? = when (this) {
    Page.Appearance -> R.string.settings_appearance_summary
    Page.NowPlaying -> R.string.settings_now_playing_summary
    Page.BottomBar -> R.string.settings_bottom_bar_summary
    Page.HomeGrid -> R.string.settings_home_grid_summary
    Page.Playback -> R.string.settings_playback_summary
    Page.Downloads -> null
    Page.Data -> R.string.settings_data_summary
    Page.Server -> R.string.settings_server_summary
    Page.About -> R.string.settings_about_summary
}

@DrawableRes
private fun Page.icon(): Int = when (this) {
    Page.Appearance -> R.drawable.ic_palette
    Page.NowPlaying -> R.drawable.ic_play_arrow
    Page.BottomBar -> R.drawable.ic_menu
    Page.HomeGrid -> R.drawable.ic_grid_view
    Page.Playback -> R.drawable.ic_music_note
    Page.Downloads -> R.drawable.ic_download
    Page.Data -> R.drawable.ic_album
    Page.Server -> R.drawable.ic_cloud
    Page.About -> R.drawable.ic_info
}

/** The test tag of the card of a page in the root list. */
fun settingsCardTag(page: Page) = "settings-card-${page.name}"

/** The root list of Settings (ANDROID_DESIGN.md, section 7.11): one card for each page, and About after a gap. */
@Composable
fun SettingsRoot(onBack: () -> Unit, onOpen: (Page) -> Unit) {
    val session by LocalCore.current.session.collectAsStateWithLifecycle()
    val serverSummary = session.serverSummary() ?: stringResource(R.string.settings_server_summary)
    val downloads by LocalCore.current.downloads.collectAsStateWithLifecycle()
    val usedSummary = Formatter.formatShortFileSize(LocalContext.current, downloads?.readyBytes ?: 0)
    val main = Page.entries - Page.About
    SettingsPage(title = stringResource(R.string.tab_settings), onBack = onBack) {
        Column(modifier = Modifier.padding(horizontal = ScreenMargin), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            main.forEachIndexed { index, page ->
                SettingsCard(
                    icon = page.icon(),
                    title = stringResource(page.title()),
                    summary = when (page) {
                        Page.Server -> serverSummary
                        Page.Downloads -> usedSummary
                        else -> stringResource(checkNotNull(page.summary()))
                    },
                    shape = groupShape(index, main.size),
                    onClick = { onOpen(page) },
                    modifier = Modifier.testTag(settingsCardTag(page)),
                )
            }
            Spacer(Modifier.height(12.dp))
            SettingsCard(
                icon = Page.About.icon(),
                title = stringResource(Page.About.title()),
                summary = stringResource(checkNotNull(Page.About.summary())),
                shape = RoundedCornerShape(CARD_RADIUS),
                onClick = { onOpen(Page.About) },
                modifier = Modifier.testTag(settingsCardTag(Page.About)),
            )
        }
    }
}

private val CARD_RADIUS = 24.dp
private val INNER_RADIUS = 6.dp

/** The corners of a card in a group: the first card has round top corners, the last has round bottom corners (section 4). */
private fun groupShape(index: Int, count: Int) = RoundedCornerShape(
    topStart = if (index == 0) CARD_RADIUS else INNER_RADIUS,
    topEnd = if (index == 0) CARD_RADIUS else INNER_RADIUS,
    bottomStart = if (index == count - 1) CARD_RADIUS else INNER_RADIUS,
    bottomEnd = if (index == count - 1) CARD_RADIUS else INNER_RADIUS,
)

/** The line of the card "Server": the address without the scheme, a comma, and the user. `null` without a server. */
private fun SessionView?.serverSummary(): String? {
    val address = this?.serverUrl?.substringAfter("://")?.trimEnd('/')?.takeIf { it.isNotEmpty() } ?: return null
    val user = userName.takeIf { it.isNotEmpty() }
    return if (user == null) address else "$address, $user"
}

/** The page of Settings that [page] names. */
@Composable
fun SettingsDetailScreen(
    page: Page,
    model: SettingsModel,
    onBack: () -> Unit,
    onOpenEqualizer: () -> Unit = {},
    onOpenVisualiser: () -> Unit = {},
) {
    val settings: AppSettings = LocalSettings.current
    val session by LocalCore.current.session.collectAsStateWithLifecycle()
    when (page) {
        Page.Appearance -> AppearancePage(settings, model, onBack)
        Page.NowPlaying -> NowPlayingPage(settings, model, onBack, onOpenVisualiser = onOpenVisualiser)
        Page.BottomBar -> BottomBarPage(settings, model, onBack)
        Page.HomeGrid -> HomeGridPage(settings, model, onBack)
        Page.Playback -> PlaybackPage(settings, model, onBack, onOpenEqualizer = onOpenEqualizer)
        Page.Downloads -> DownloadsPage(settings, model, onBack)
        Page.Data -> DataPage(settings, model, onBack)
        Page.Server -> ServerPage(session, model, onBack)
        Page.About -> AboutPage(onBack)
    }
}
