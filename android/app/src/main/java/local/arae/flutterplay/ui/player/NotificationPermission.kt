// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.ui.common.LocalSettings

/**
 * Asks for the permission to show notifications before the first playback of the session of the app, then runs the playback.
 * The playback runs after the answer, also after a refusal: a media notification does not need the permission
 * (developer.android.com/develop/ui/views/notifications/notification-permission, "Exemptions").
 * The user is asked once. The app keeps that fact in DataStore (`notificationAsked`). The system stops the dialog by itself
 * after repeated refusals.
 */
@Composable
fun rememberNotificationPermission(): (proceed: () -> Unit) -> Unit {
    val context = LocalContext.current
    val settings = (context.applicationContext as FlutterplayApplication).settings
    val asked by rememberUpdatedState(LocalSettings.current.notificationAsked)
    var pending by remember { mutableStateOf<(() -> Unit)?>(null) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        pending?.invoke()
        pending = null
    }
    return remember(context, launcher, settings) {
        { proceed ->
            val granted = context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
            if (granted || asked) {
                proceed()
            } else {
                settings.update { it.copy(notificationAsked = true) }
                pending = proceed
                launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
        }
    }
}
