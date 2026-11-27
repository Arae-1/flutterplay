// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.google.android.apps.common.testing.accessibility.framework.integrations.espresso.AccessibilityValidator
import org.junit.Assert.assertNotNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Proves that the Accessibility Test Framework finds a problem in a Compose screen on this device, so that a pass of
 * [AccessibilityTest] means something. The screen has a small clickable box with no label. The test needs no server.
 */
@RunWith(AndroidJUnit4::class)
class AccessibilityValidatorTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun theFrameworkFindsAnUnlabelledSmallTarget() {
        compose.setContent {
            Box(modifier = Modifier.size(20.dp).background(Color.Gray).clickable { })
        }
        compose.waitForIdle()
        var failure: Throwable? = null
        compose.runOnUiThread {
            try {
                AccessibilityValidator().setRunChecksFromRootView(true).check(compose.activity.window.decorView)
            } catch (error: Throwable) {
                failure = error
            }
        }
        assertNotNull("The framework found no problem in a small clickable box without a label", failure)
    }
}
