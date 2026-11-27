// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.data.FakeServerSession.ServerPlaylist
import local.arae.flutterplay.ui.detail.PlaylistTags
import local.arae.flutterplay.ui.lists.PlaylistsTags
import local.arae.flutterplay.ui.player.NameConfirmTag
import local.arae.flutterplay.ui.player.NameFieldTag
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The writes to the playlists and their messages, against `flutterplay-fakeserver`: create, rename, add a song, reorder, remove a song,
 * delete, a playlist of another user (read only), and the message for a write that the server refuses. Each test checks the screen
 * and the state of the server. The server of the library tests is enough (`--artists 100 --albums 10 --songs 3`).
 * Pass the address with `-e serverUrl http://127.0.0.1:<port>`. The tests are skipped without it.
 */
@RunWith(AndroidJUnit4::class)
class PlaylistEditTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        FakeServerSession.signInAndSync(playlists = listOf(OTHER_USER_PLAYLIST))
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            FakeServerSession.failEndpoint("")
            FakeServerSession.forget()
        }
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String, substring: Boolean = false) =
        compose.waitUntil(WAIT_MS) { compose.onAllNodesWithText(text, substring = substring).fetchSemanticsNodes().isNotEmpty() }

    private fun waitForGone(text: String) = compose.waitUntil(WAIT_MS) { !shown(text) }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    private fun serverPlaylist(id: String): ServerPlaylist? = FakeServerSession.serverPlaylists().firstOrNull { it.id == id }

    /** Wait until the server has the playlist in the state that [check] accepts. The write of the app takes a moment. */
    private fun waitForServer(id: String, check: (ServerPlaylist?) -> Boolean) = compose.waitUntil(WAIT_MS) { check(serverPlaylist(id)) }

    private fun openPlaylists() {
        click("Playlists")
        waitForText("3 playlists")
    }

    /** Open the playlist [name] and wait for its first song [firstSong]. */
    private fun openPlaylist(name: String, firstSong: String) {
        openPlaylists()
        click(name)
        waitForText(firstSong)
    }

    private fun openFavouritesMix() = openPlaylist("Favourites mix", firstSong = "Song 0000-0-01")

    /** The distance of the title of a song from the top of the screen. */
    private fun topOf(title: String): Float = compose.onNodeWithText(title).fetchSemanticsNode().boundsInRoot.top

    private fun openPlaylistMenu() {
        compose.onNodeWithTag(PlaylistTags.Menu).performClick()
    }

    @Test
    fun aNewPlaylistShowsInTheListAndOnTheServer() {
        openPlaylists()
        compose.onNodeWithTag(PlaylistsTags.New).performClick()
        compose.onNodeWithTag(NameFieldTag).performTextInput("Road trip")
        compose.onNodeWithTag(NameConfirmTag).performClick()
        waitForText("4 playlists")
        waitForText("Road trip")
        val created = FakeServerSession.serverPlaylists().first { it.name == "Road trip" }
        assertEquals("ann", created.owner)
        assertTrue(created.songIds.isEmpty())
        assertFalse(created.isPublic)
    }

    @Test
    fun aPlaylistCanBeRenamedAndMadePublic() {
        openFavouritesMix()
        openPlaylistMenu()
        click("Rename")
        compose.onNodeWithTag(NameFieldTag).performTextReplacement("Evening")
        compose.onNodeWithTag(NameConfirmTag).performClick()
        waitForText("Evening")
        waitForServer("p1") { it?.name == "Evening" }

        openPlaylistMenu()
        click("Make public")
        waitForText("Public", substring = true)
        waitForServer("p1") { it?.isPublic == true }
        openPlaylistMenu()
        waitForText("Make private")
    }

    @Test
    fun aSongOfTheSongMenuGoesToAPlaylistOfTheUser() {
        click("Songs")
        waitForText("Song 0000-0-00")
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        click("Add to playlist")
        // The picker lists the playlists of the user. The playlist of another user is read only, so it is not there.
        waitForText("Empty")
        assertFalse(shown("Bob mix"))
        click("Empty")
        waitForText("Added 1 song to Empty")
        waitForServer("p2") { it?.songIds?.size == 1 }
    }

    @Test
    fun aPlaylistCanBeReorderedAndASongRemoved() {
        openFavouritesMix()
        assertEquals(listOf("s0-0-1", "s0-0-0"), serverPlaylist("p1")?.songIds)

        // Drag the handle of the first song down by one row and a bit.
        val row = (ROW_DP * InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics.density)
        compose.onAllNodesWithContentDescription("Move", useUnmergedTree = true)[0].performTouchInput {
            down(center)
            // Many small steps: the gesture detector needs the touch slop first, then the moves.
            repeat(DRAG_STEPS) { moveBy(Offset(0f, row * 1.3f / DRAG_STEPS)) }
            up()
        }
        waitForServer("p1") { it?.songIds == listOf("s0-0-0", "s0-0-1") }
        compose.waitUntil(WAIT_MS) { topOf("Song 0000-0-00") < topOf("Song 0000-0-01") }

        // The menu of the first song (the menu of the playlist comes first on the screen).
        compose.onAllNodesWithContentDescription("More options")[1].performClick()
        click("Remove from playlist")
        waitForServer("p1") { it?.songIds == listOf("s0-0-1") }
        waitForGone("Song 0000-0-00")
    }

    @Test
    fun aPlaylistIsDeletedOnlyAfterTheConfirmation() {
        openFavouritesMix()
        openPlaylistMenu()
        click("Delete")
        waitForText("Delete \"Favourites mix\"?")
        click("Cancel")
        waitForGone("Delete playlist")
        assertNotNull(serverPlaylist("p1"))

        openPlaylistMenu()
        click("Delete")
        compose.onNodeWithTag(PlaylistTags.DeleteConfirm).performClick()
        waitForServer("p1") { it == null }
        // The app goes back to the list, and the list no longer has the playlist.
        waitForText("2 playlists")
        assertFalse(shown("Favourites mix"))
    }

    @Test
    fun aPlaylistOfAnotherUserHasNoControlsToChangeIt() {
        openPlaylists()
        // The list names the owner of a playlist that is not the user's own.
        waitForText("1 song · bob")
        click("Bob mix")
        waitForText("Song 0000-0-00")
        assertTrue(compose.onAllNodesWithTag(PlaylistTags.Menu).fetchSemanticsNodes().isEmpty())
        assertTrue(compose.onAllNodesWithContentDescription("Move", useUnmergedTree = true).fetchSemanticsNodes().isEmpty())
        // The menu of the song has no entry that removes it from the playlist.
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        waitForText("Add to queue")
        assertFalse(shown("Remove from playlist"))
    }

    @Test
    fun aWriteThatTheServerRefusesShowsAMessage() {
        openFavouritesMix()
        FakeServerSession.failEndpoint("updatePlaylist")
        openPlaylistMenu()
        click("Rename")
        compose.onNodeWithTag(NameFieldTag).performTextReplacement("Never")
        compose.onNodeWithTag(NameConfirmTag).performClick()
        waitForText("The server did not accept the change to the playlist.")
        assertEquals("Favourites mix", serverPlaylist("p1")?.name)
        waitForText("Favourites mix")
    }

    @Test
    fun aFavouriteThatTheServerRefusesShowsAMessage() {
        click("Songs")
        waitForText("Song 0000-0-00")
        FakeServerSession.failEndpoint("star")
        compose.onAllNodesWithContentDescription("More options")[0].performClick()
        click("Favourite")
        waitForText("The server did not save the favourite.")
    }

    private companion object {
        const val WAIT_MS = 60_000L

        /** The height of a song row: a cover of 56 dp and the padding of the row. */
        const val ROW_DP = 72f

        const val DRAG_STEPS = 10

        val OTHER_USER_PLAYLIST = ServerPlaylist("pb", "Bob mix", "bob", true, listOf("s0-0-0"))
    }
}
