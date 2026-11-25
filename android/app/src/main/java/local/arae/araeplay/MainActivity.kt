// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val input = startupInput(intent)
        setContent { AraeplayRoot(input) }
    }
}
