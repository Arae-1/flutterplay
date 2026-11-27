// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.platform

import android.content.Context

/**
 * The start of the TLS verifier of the Rust core (`rustls-platform-verifier`). The verifier asks the certificate checker of
 * Android through the JVM, so it needs the application context. Call [start] once, before the core starts.
 */
object TlsVerifier {
    init {
        // JNA, which the UniFFI bindings use, does not bind the native method below. System.loadLibrary does.
        System.loadLibrary("flutterplay_android")
    }

    fun start(context: Context) = startVerifier(context.applicationContext)

    @JvmStatic
    private external fun startVerifier(context: Context)
}
