// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.data

import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import local.arae.araeplay.core.AppPaths
import local.arae.araeplay.core.CoreHandle
import local.arae.araeplay.core.CoreUpdate
import local.arae.araeplay.core.ForeignSecretStore
import local.arae.araeplay.core.SessionView
import local.arae.araeplay.core.UpdateListener
import local.arae.araeplay.network.RequestPolicy

/**
 * The Rust core and its updates as flows (ANDROID_ARCHITECTURE.md, section 5.1). The `Application` class owns the only instance.
 * The core calls [onUpdate] from a thread of its own. The state goes to [session] (a `StateFlow`: the screens read the latest value).
 * Every update also goes to [updates] (a `SharedFlow`: an event reaches the collectors that are active at that time).
 */
class CoreSession(paths: AppPaths, secrets: ForeignSecretStore) : UpdateListener {
    private val sessionState = MutableStateFlow<SessionView?>(null)
    private val updateEvents = MutableSharedFlow<CoreUpdate>(
        extraBufferCapacity = EVENT_BUFFER,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    /** The state of the session. `null` until the core sent the first state. */
    val session: StateFlow<SessionView?> = sessionState.asStateFlow()

    val updates: SharedFlow<CoreUpdate> = updateEvents.asSharedFlow()

    private val libraryRevisionState = MutableStateFlow(0L)

    /** Grows each time the library cache changes. A list that the screen shows reads its rows again. */
    val libraryRevision: StateFlow<Long> = libraryRevisionState.asStateFlow()

    // The flows come first: the core can call onUpdate while `start` runs.
    private val handle = CoreHandle.start(paths, secrets, this)

    /** The library queries of the core: lists as pages, details, search, and the cover addresses. */
    val library: CoreHandle get() = handle

    /** The rule of the app for plain HTTP: the core knows which address the user confirmed. */
    val requestPolicy = RequestPolicy { url -> handle.allowsRequest(url.toString()) }

    override fun onUpdate(update: CoreUpdate) {
        when (update) {
            is CoreUpdate.Session -> sessionState.value = update.session
            is CoreUpdate.LibraryChanged -> libraryRevisionState.value = update.revision
        }
        updateEvents.tryEmit(update)
    }

    /**
     * Test the login and save the profile and the password. [plainHttpConfirmed] is the answer of the user to the
     * warning about a connection without TLS. The result comes as a new [session] state.
     */
    fun signIn(address: String, userName: String, password: String, plainHttpConfirmed: Boolean) =
        handle.signIn(address, userName, password, plainHttpConfirmed)

    fun signInAgain() = handle.signInAgain()

    fun forgetServer() = handle.forgetServer()

    private companion object {
        const val EVENT_BUFFER = 64
    }
}
