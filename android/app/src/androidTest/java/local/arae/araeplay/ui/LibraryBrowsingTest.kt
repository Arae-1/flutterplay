// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui

import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import local.arae.araeplay.MainActivity
import local.arae.araeplay.data.FakeServerSession
import local.arae.araeplay.ui.common.ListTag
import org.junit.After
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The library screens against `araeplay-fakeserver` (100 artists, 1000 albums, 3000 songs): the screens list the rows of the
 * server, a list reads its next page when the user scrolls, and a list of 1000 items reaches its last row.
 * Pass the address of the server with `-e serverUrl http://127.0.0.1:<port>`. The tests are skipped without it.
 */
@RunWith(AndroidJUnit4::class)
class LibraryBrowsingTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        // The Favourites test needs a starred album. Another test class can leave other marks on the server.
        FakeServerSession.control("""{"recentAlbumIds":["al0-0","al0-1"],"frequentAlbumIds":["al1-0"],"starredIds":["s0-0-0","al0-0"]}""")
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) FakeServerSession.forget()
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) {
        compose.waitUntil(WAIT_MS) { shown(text) }
    }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    /** Scroll to the last row that the list has now. A list that reads pages gets its next page, so repeat this. */
    private fun scrollToLoadedEnd() {
        val list = compose.onNodeWithTag(ListTag)
        // The count of rows is not known to the test. Find the last valid index: a larger index is refused.
        var valid = 0
        var refused = LARGEST_INDEX
        while (refused - valid > 1) {
            val middle = (valid + refused) / 2
            if (runCatching { list.performScrollToIndex(middle) }.isSuccess) valid = middle else refused = middle
        }
        list.performScrollToIndex(valid)
        compose.waitForIdle()
    }

    /** Scroll down, page after page, until a row with [text] shows. */
    private fun scrollUntilShown(text: String) {
        repeat(MAX_SCROLLS) {
            if (shown(text)) return
            scrollToLoadedEnd()
        }
        waitForText(text)
    }

    @Test
    fun homeShowsTheTilesAndTheListsOfTheServer() {
        for (tile in listOf("Albums", "Artists", "Songs", "Playlists", "Favourites", "Random")) waitForText(tile)
        waitForText("Recently played")
        waitForText("Album 0000-0")
        // The lists are rows under the tiles: items 2 and 3 are the first list, 4 and 5 the second.
        compose.onNodeWithTag(ListTag).performScrollToIndex(FREQUENT_HEADER_INDEX)
        waitForText("Frequently played")
        compose.onNodeWithTag(ListTag).performScrollToIndex(RANDOM_HEADER_INDEX)
        waitForText("Random albums")
    }

    @Test
    fun libraryShowsAllTilesAndTheNewestAlbums() {
        compose.onAllNodesWithContentDescription("Library")[0].performClick()
        for (tile in listOf("Genres", "Recently played", "Random")) waitForText(tile)
        waitForText("Recently added")
    }

    @Test
    fun theArtistListShowsAllArtists() {
        click("Artists")
        waitForText("100 artists")
        waitForText("Artist 0000")
        scrollUntilShown("Artist 0099")
    }

    @Test
    fun theAlbumListPagesThroughAThousandAlbums() {
        click("Albums")
        waitForText("1000 albums")
        waitForText("Album 0000-0")
        scrollUntilShown("Album 0099-9")
    }

    @Test
    fun theSongListPagesThroughThreeThousandSongs() {
        click("Songs")
        waitForText("3000 songs")
        waitForText("Song 0000-0-00")
        scrollUntilShown("Song 0099-9-02")
    }

    @Test
    fun aGenreShowsItsAlbums() {
        compose.onAllNodesWithContentDescription("Library")[0].performClick()
        click("Genres")
        waitForText("2 genres")
        click("Rock")
        waitForText("500 albums")
    }

    @Test
    fun anAlbumShowsItsSongs() {
        click("Albums")
        click("Album 0000-0")
        waitForText("Song 0000-0-00")
        waitForText("Song 0000-0-02")
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasText("3 songs", substring = true)).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun anArtistShowsTheAlbums() {
        click("Artists")
        click("Artist 0000")
        waitForText("10 albums")
        // The albums of an artist start with the newest year.
        waitForText("Album 0000-9")
    }

    @Test
    fun aPlaylistShowsItsSongs() {
        click("Playlists")
        click("Favourites mix")
        waitForText("Song 0000-0-01")
    }

    @Test
    fun favouritesShowTheStarredItems() {
        click("Favourites")
        waitForText("Album 0000-0")
    }

    @Test
    fun theSearchShowsTheResultsOfTheServer() {
        compose.onAllNodesWithContentDescription("Search")[0].performClick()
        compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().isNotEmpty() }
        compose.onNode(hasSetTextAction()).performTextInput("Album 0001")
        waitForText("Album 0001-0")
        waitForText("Album 0001-9")
    }

    private companion object {
        const val WAIT_MS = 60_000L
        const val LARGEST_INDEX = 65_536
        const val MAX_SCROLLS = 60
        const val FREQUENT_HEADER_INDEX = 4
        const val RANDOM_HEADER_INDEX = 6
    }
}
