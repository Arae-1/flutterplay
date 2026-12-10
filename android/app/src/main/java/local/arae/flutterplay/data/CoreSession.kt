// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import android.os.SystemClock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.PinRow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import local.arae.flutterplay.core.AppPaths
import local.arae.flutterplay.core.CoreHandle
import local.arae.flutterplay.core.CoreUpdate
import local.arae.flutterplay.core.EqualizerStateView
import local.arae.flutterplay.core.ForeignAudioPlayer
import local.arae.flutterplay.core.ForeignDiscoveryBrowser
import local.arae.flutterplay.core.ForeignDiscoveryPublisher
import local.arae.flutterplay.core.ForeignSecretStore
import local.arae.flutterplay.core.FoundGroupView
import local.arae.flutterplay.core.DownloadsView
import local.arae.flutterplay.core.GroupEventView
import local.arae.flutterplay.core.GroupModeView
import local.arae.flutterplay.core.GroupSongView
import local.arae.flutterplay.core.GroupStateView
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.NoticeView
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.OfflineSettingsView
import local.arae.flutterplay.core.OfflineView
import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.PlaylistExportView
import local.arae.flutterplay.core.QueueChange
import local.arae.flutterplay.core.QueueRow
import local.arae.flutterplay.core.RootProblemView
import local.arae.flutterplay.core.ScrobbleView
import local.arae.flutterplay.core.SessionView
import local.arae.flutterplay.core.SongOfflineState
import local.arae.flutterplay.core.SleepView
import local.arae.flutterplay.core.StorageMoveFinishedView
import local.arae.flutterplay.core.StreamFormatView
import local.arae.flutterplay.core.StreamView
import local.arae.flutterplay.core.UpdateListener
import local.arae.flutterplay.network.RequestPolicy

/**
 * The Rust core and its updates as flows (ANDROID_ARCHITECTURE.md, section 5.1). The `Application` class owns the only instance.
 * The core calls [onUpdate] from a thread of its own. The state goes to [session] (a `StateFlow`: the screens read the latest value).
 * Every update also goes to [updates] (a `SharedFlow`: an event reaches the collectors that are active at that time).
 */
data class LastJoinAttempt(
    val address: String,
    val port: UShort,
    val key: String,
    val name: String,
)

class CoreSession(
    paths: AppPaths,
    secrets: ForeignSecretStore,
    audio: ForeignAudioPlayer,
    secondaryAudio: ForeignAudioPlayer,
    discoveryPublisher: ForeignDiscoveryPublisher? = null,
    discoveryBrowser: ForeignDiscoveryBrowser? = null,
) : UpdateListener {
    private val sessionState = MutableStateFlow<SessionView?>(null)
    private val updateEvents = MutableSharedFlow<CoreUpdate>(
        extraBufferCapacity = EVENT_BUFFER,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    /** The state of the session. `null` until the core sent the first state. */
    val session: StateFlow<SessionView?> = sessionState.asStateFlow()

    val updates: SharedFlow<CoreUpdate> = updateEvents.asSharedFlow()

    private val noticeEvents = MutableSharedFlow<NoticeView>(
        extraBufferCapacity = NOTICE_BUFFER,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    /**
     * The messages for the user: a write that failed, songs that were skipped, an action that needs the server. The shell shows each one
     * as a short message. A message that comes while nobody collects is lost, which is right: it is about something that just happened.
     */
    val notices: SharedFlow<NoticeView> = noticeEvents.asSharedFlow()

    private val playlistExportEvents = MutableSharedFlow<PlaylistExportView>(
        extraBufferCapacity = EVENT_BUFFER,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    /** Results of `CoreHandle.exportPlaylistCode`. */
    val playlistExports: SharedFlow<PlaylistExportView> = playlistExportEvents.asSharedFlow()

    private val libraryRevisionState = MutableStateFlow(0L)

    /** Grows each time the library cache changes. A list that the screen shows reads its rows again. */
    val libraryRevision: StateFlow<Long> = libraryRevisionState.asStateFlow()

    private val playerState = MutableStateFlow<PlayerView?>(null)
    private val queueRows = MutableStateFlow<List<QueueRow>>(emptyList())
    private val upNextIds = MutableStateFlow<List<ULong>>(emptyList())
    private val sleepState = MutableStateFlow<SleepView?>(null)
    private val streamState = MutableStateFlow(StreamView("", 0, 0, 0))
    private val offlineState = MutableStateFlow(OfflineView(OfflineKindView.ONLINE, probing = false))
    private val downloadsState = MutableStateFlow<DownloadsView?>(null)
    private val playableOnlyState = MutableStateFlow(false)
    private val equalizerState = MutableStateFlow<EqualizerStateView?>(null)
    private val scrobbleState = MutableStateFlow(ScrobbleView(enabled = true, privateMode = false))
    private val playingFromState = MutableStateFlow<String?>(null)
    private val groupState = MutableStateFlow<GroupStateView?>(null)
    private val foundGroupsState = MutableStateFlow<List<FoundGroupView>>(emptyList())
    private val groupEventsFlow = MutableSharedFlow<GroupEventView>(
        extraBufferCapacity = EVENT_BUFFER,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )
    private val localMessagesFlow = MutableSharedFlow<String>(
        extraBufferCapacity = NOTICE_BUFFER,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )
    private val offlineSettingsState = MutableStateFlow<OfflineSettingsView?>(null)
    private val folderRejectedEvents = MutableSharedFlow<RootProblemView>(
        extraBufferCapacity = EVENT_BUFFER,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )
    private val storageMoveFinishedEvents = MutableSharedFlow<StorageMoveFinishedView>(
        extraBufferCapacity = EVENT_BUFFER,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    /** The state of the player. `null` until the core sent the first state. The player has flows of its own: it updates often. */
    val player: StateFlow<PlayerView?> = playerState.asStateFlow()

    /** The rows of the queue, in list order. */
    val queue: StateFlow<List<QueueRow>> = queueRows.asStateFlow()

    /** The ids of the queue entries after the current song, in the order in which they play. */
    val upNext: StateFlow<List<ULong>> = upNextIds.asStateFlow()

    val sleepTimer: StateFlow<SleepView?> = sleepState.asStateFlow()

    /** What the player knows about the stream that plays now. */
    val stream: StateFlow<StreamView> = streamState.asStateFlow()

    /** The offline mode of the app. The core is online until it says otherwise. */
    val offline: StateFlow<OfflineView> = offlineState.asStateFlow()

    /** True while the lists show only the items that have a song on the device (offline mode). The lists read again when it changes. */
    val playableOnly: StateFlow<Boolean> = playableOnlyState.asStateFlow()

    /** The filter of a list call for the mode of the app: offline mode adds the rule "only songs on the device" (OFFLINE_DESIGN.md, section 4.6). */
    fun visible(filter: ListFilter): ListFilter = filter.copy(playableOnly = playableOnlyState.value)

    /**
     * The state of the downloads: the counts, the files that load, and the reason why they stop. `null` until the core sent the first state.
     * The state comes up to 4 times each second while files load, so it has a flow of its own, like the player.
     */
    val downloads: StateFlow<DownloadsView?> = downloadsState.asStateFlow()

    /** The state of the equalizer, or `null` until the core sends it. */
    val equalizer: StateFlow<EqualizerStateView?> = equalizerState.asStateFlow()

    /** The state of scrobbling. */
    val scrobble: StateFlow<ScrobbleView> = scrobbleState.asStateFlow()

    /** The label of the playback source (e.g. album, playlist, artist) for the Queue screen. */
    val playingFrom: StateFlow<String?> = playingFromState.asStateFlow()

    /** The state of group listening, or null until the first update. */
    val group: StateFlow<GroupStateView?> = groupState.asStateFlow()

    /** Discovered groups on the local network. */
    val foundGroups: StateFlow<List<FoundGroupView>> = foundGroupsState.asStateFlow()

    /** Events emitted by group listening. */
    val groupEvents: SharedFlow<GroupEventView> = groupEventsFlow.asSharedFlow()

    /** Short UI messages posted locally (e.g. disabled group control, copied join key). */
    val messages: SharedFlow<String> = localMessagesFlow.asSharedFlow()

    /** Offline settings reported by the core after a folder choice or storage move. */
    val offlineSettings: StateFlow<OfflineSettingsView?> = offlineSettingsState.asStateFlow()

    /** Emitted when a chosen offline storage folder is rejected by the core. */
    val folderRejected: SharedFlow<RootProblemView> = folderRejectedEvents.asSharedFlow()

    /** Emitted when an offline storage move finishes or is cancelled. */
    val storageMoveFinished: SharedFlow<StorageMoveFinishedView> = storageMoveFinishedEvents.asSharedFlow()

    /** Last manual or discovered join parameters kept in memory for "Join again". */
    var lastJoinAttempt: LastJoinAttempt? = null
        private set

    /** Record the label of the playback source, or null to clear it. */
    fun setPlayingFrom(label: String?) {
        playingFromState.value = label?.takeIf { it.isNotBlank() }
    }

    // The flows come first: the core can call onUpdate while `start` runs.
    private val handle = CoreHandle.start(paths, secrets, audio, secondaryAudio, this, discoveryPublisher, discoveryBrowser)

    private val pinRows = MutableStateFlow<List<PinRow>>(emptyList())

    /**
     * The pins, sorted by name. The list reads again when the pins or the counts of the files change (not for each byte that loads),
     * and when the session changes (a sign out removes the pins).
     */
    val pins: StateFlow<List<PinRow>> = pinRows.asStateFlow()

    private val pinByKeyMap = MutableStateFlow<Map<Pair<PinKindView, String>, PinRow>>(emptyMap())

    /** The pins indexed by kind and id, for O(1) lookup per visible row. */
    val pinMap: StateFlow<Map<Pair<PinKindView, String>, PinRow>> = pinByKeyMap.asStateFlow()

    private val songStateMap = MutableStateFlow<Map<String, SongOfflineState>>(emptyMap())

    /** The state of every song that a pin needs, by song id. It reads again at the same changes as [pins]. */
    val songStates: StateFlow<Map<String, SongOfflineState>> = songStateMap.asStateFlow()

    /** The scope of the work that lives as long as the core: the reads of the pins and the calls that Kotlin starts and does not wait for. */
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    init {
        scope.launch {
            combine(
                downloadsState.filterNotNull().map { listOf(it.revision, it.queued, it.downloading, it.ready, it.failed, it.waitingForRetry) },
                sessionState.map { it?.phase },
            ) { counts, phase -> counts to phase }
                .distinctUntilChanged()
                .collect {
                    val rows = runCatching { handle.pins() }.getOrDefault(emptyList())
                    pinRows.value = rows
                    pinByKeyMap.value = rows.associateBy { it.kind to it.id }
                    songStateMap.value = runCatching {
                        handle.allSongStates().associate { it.songId to it.state }
                    }.getOrDefault(emptyMap())
                }
        }
    }

    /** The library queries of the core: lists as pages, details, search, and the cover addresses. */
    val library: CoreHandle get() = handle

    /**
     * Replace the queue with the song and its similar songs (the core sends a message when it cannot). The call does not wait for the core,
     * and it does not end when the screen that started it closes.
     */
    fun playSimilar(songId: String) {
        scope.launch { runCatching { handle.playSimilar(songId) } }
    }

    /** The rule of the app for plain HTTP: the core knows which address the user confirmed. */
    val requestPolicy = RequestPolicy { url -> handle.allowsRequest(url.toString()) }

    override fun onUpdate(update: CoreUpdate) {
        when (update) {
            is CoreUpdate.Session -> sessionState.value = update.session
            is CoreUpdate.LibraryChanged -> libraryRevisionState.value = update.revision
            is CoreUpdate.Player -> playerState.value = update.player
            is CoreUpdate.Queue -> {
                val updated = update.change.applyTo(queueRows.value)
                queueRows.value = updated
                if (updated.isEmpty()) playingFromState.value = null
            }
            is CoreUpdate.UpNext -> upNextIds.value = update.entryIds
            is CoreUpdate.SleepTimer -> sleepState.value = update.sleep
            is CoreUpdate.Stream -> streamState.value = update.stream
            is CoreUpdate.Notice -> noticeEvents.tryEmit(update.notice)
            is CoreUpdate.Offline -> {
                offlineState.value = update.offline
                playableOnlyState.value = playableOnly(update.offline.kind)
            }
            is CoreUpdate.Downloads -> downloadsState.value = update.downloads
            is CoreUpdate.Equalizer -> equalizerState.value = update.state
            is CoreUpdate.Scrobble -> scrobbleState.value = update.scrobble
            is CoreUpdate.PlaylistExport -> playlistExportEvents.tryEmit(update.export)
            is CoreUpdate.BookmarksChanged -> Unit
            is CoreUpdate.RadioStationsChanged -> Unit
            is CoreUpdate.Group -> groupState.value = update.group
            is CoreUpdate.GroupEvent -> groupEventsFlow.tryEmit(update.event)
            is CoreUpdate.GroupsFound -> foundGroupsState.value = update.groups
            is CoreUpdate.OfflineSettings -> offlineSettingsState.value = update.settings
            is CoreUpdate.FolderRejected -> folderRejectedEvents.tryEmit(update.problem)
            is CoreUpdate.StorageMoveFinished -> storageMoveFinishedEvents.tryEmit(update.result)
        }
        // The player updates come often. They stay out of the event flow, which drops the oldest events.
        if (update is CoreUpdate.Session ||
            update is CoreUpdate.LibraryChanged ||
            update is CoreUpdate.BookmarksChanged ||
            update is CoreUpdate.RadioStationsChanged
        ) {
            updateEvents.tryEmit(update)
        }
    }

    /**
     * Test the login and save the profile and the password. [plainHttpConfirmed] is the answer of the user to the
     * warning about a connection without TLS. The result comes as a new [session] state.
     */
    fun signIn(address: String, userName: String, password: String, plainHttpConfirmed: Boolean) =
        handle.signIn(address, userName, password, plainHttpConfirmed)

    fun signInAgain() = handle.signInAgain()

    /** The position that the screens show after a seek (see [SeekHold]). */
    val seekHold = SeekHold()

    /** Seek in the song. The screens show [positionMs] until the player reports the new position. */
    fun seek(positionMs: Long) {
        seekHold.begin(positionMs, SystemClock.elapsedRealtimeNanos())
        handle.seek(positionMs)
    }

    /** Show a message that the app makes itself (the core sends the others). */
    fun postNotice(notice: NoticeView) {
        noticeEvents.tryEmit(notice)
    }

    /** Show a short snackbar message that replaces any previous snackbar. */
    fun postMessage(message: String) {
        localMessagesFlow.tryEmit(message)
    }

    fun groupJoin(address: String, port: UShort, key: String, name: String) {
        lastJoinAttempt = LastJoinAttempt(address, port, key, name)
        handle.groupJoin(address, port, key, name)
    }

    fun groupHost(groupName: String, displayName: String, mode: GroupModeView, port: UShort = 0u) =
        handle.groupHost(groupName, displayName, mode, port)

    fun groupLeave() = handle.groupLeave()
    fun groupSetMode(mode: GroupModeView) = handle.groupSetMode(mode)
    fun groupKick(memberId: UInt) = handle.groupKick(memberId)
    fun groupSetMute(muted: Boolean) = handle.groupSetMute(muted)
    fun groupSetLatencyOffset(offsetMs: Int) = handle.groupSetLatencyOffset(offsetMs)
    fun groupResend() = handle.groupResend()
    fun groupSuggest(song: GroupSongView) = handle.groupSuggest(song)
    fun groupAccept(suggestionId: ULong, atEnd: Boolean) = handle.groupAccept(suggestionId, atEnd)
    fun groupReject(suggestionId: ULong) = handle.groupReject(suggestionId)
    fun groupWithdraw(suggestionId: ULong) = handle.groupWithdraw(suggestionId)
    fun groupRemove(itemId: ULong) = handle.groupRemove(itemId)
    fun groupMove(itemId: ULong, afterItemId: ULong) = handle.groupMove(itemId, afterItemId)
    fun groupPlayItem(itemId: ULong) = handle.groupPlayItem(itemId)
    fun groupClear() = handle.groupClear()
    fun groupStartBrowsing() = handle.groupStartBrowsing()
    fun groupStopBrowsing() = handle.groupStopBrowsing()

    fun forgetServer() = handle.forgetServer()

    /**
     * Triggers a library sync (or server rescan + sync when [rescan] is true) and suspends until it finishes.
     * Posts [NoticeView.OfflineNotPossible] and returns `false` when offline.
     */
    suspend fun syncLibraryAndWait(rescan: Boolean = false): Boolean {
        if (playableOnly.value) {
            postNotice(NoticeView.OfflineNotPossible)
            return false
        }
        val startRevision = libraryRevision.value
        val wasSyncing = session.value?.syncing == true
        if (!wasSyncing) {
            if (rescan) library.rescanLibrary() else library.refreshLibrary(force = true)
            withTimeoutOrNull(SYNC_START_TIMEOUT_MS) {
                combine(session, libraryRevision) { current, rev ->
                    current?.syncing == true || rev != startRevision
                }.first { it }
            }
        }
        if (session.value?.syncing == true) {
            session.first { it?.syncing != true }
        }
        return true
    }

    private companion object {
        const val EVENT_BUFFER = 64
        const val NOTICE_BUFFER = 8
        const val SYNC_START_TIMEOUT_MS = 500L
    }
}

/** The queue after the change. The core sends the changes in order, and the rows of the old list stay as they are. */
internal fun QueueChange.applyTo(rows: List<QueueRow>): List<QueueRow> = when (this) {
    is QueueChange.Reset -> this.rows
    is QueueChange.Insert -> rows.toMutableList().also { it.addAll(at.toInt().coerceAtMost(rows.size), this.rows) }
    is QueueChange.Remove -> rows.toMutableList().also {
        val from = at.toInt()
        if (from + count.toInt() <= it.size) it.subList(from, from + count.toInt()).clear()
    }
    is QueueChange.Move -> rows.toMutableList().also {
        val first = from.toInt()
        val size = count.toInt()
        if (first + size <= it.size) {
            val moved = ArrayList(it.subList(first, first + size))
            it.subList(first, first + size).clear()
            it.addAll(to.toInt().coerceAtMost(it.size), moved)
        }
    }
    is QueueChange.Replace -> rows.toMutableList().also { list ->
        val first = at.toInt()
        this.rows.forEachIndexed { offset, row -> if (first + offset < list.size) list[first + offset] = row }
    }
}

/** The format of the core that belongs to the choice of the user. */
fun TranscodeFormat.toCore(): StreamFormatView = when (this) {
    TranscodeFormat.ServerDefault -> StreamFormatView.SERVER_DEFAULT
    TranscodeFormat.Mp3 -> StreamFormatView.MP3
    TranscodeFormat.Opus -> StreamFormatView.OPUS
}
